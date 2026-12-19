use crate::driver::{
    CapturedClip, ClipboardDriver, EchoShield, PlatformEnvironment, PlatformError,
};
use arboard::{Clipboard, ImageData};
use klip_proto::clip::{compute_fingerprint, ClipContentType};
use klip_proto::hlc::NodeId;
use std::borrow::Cow;
use std::env;
use std::sync::Mutex;

pub const X11_INCR_THRESHOLD: usize = 256 * 1024; // 256 KB

pub struct LinuxClipboardDriver {
    clipboard: Mutex<Option<Clipboard>>,
    env: PlatformEnvironment,
    echo_shield: EchoShield,
    local_node: NodeId,
    changes: Option<tokio::sync::watch::Receiver<u64>>,
    /// Size of the last copied image that was over the limit (said once, not on every poll).
    oversize_seen: Mutex<Option<(u32, u32)>>,
    /// Images are not read before this moment (an over-limit one was just seen).
    image_skip_until: Mutex<Option<std::time::Instant>>,
}

/// Remember the size of the last image that was too big. `true` the first time a size is seen, so it is mentioned once
/// and not again for every poll of a session that cannot be told about clipboard changes.
fn first_sight_of_oversize(last: &mut Option<(u32, u32)>, width: u32, height: u32) -> bool {
    if *last == Some((width, height)) {
        return false;
    }
    *last = Some((width, height));
    true
}

/// Watch the X11 CLIPBOARD selection owner with XFIXES: the X server pushes an event whenever any
/// application takes over the clipboard, so no polling is needed. Returns `None` when there is
/// no X server (pure Wayland) or XFIXES is unavailable; the caller then falls back to polling.
fn spawn_x11_change_watcher() -> Option<tokio::sync::watch::Receiver<u64>> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xfixes::{self, ConnectionExt as _};
    use x11rb::protocol::xproto::ConnectionExt as _;
    use x11rb::protocol::Event;
    use x11rb::rust_connection::RustConnection;

    env::var_os("DISPLAY")?;
    let (conn, screen) = RustConnection::connect(None).ok()?;
    let root = conn.setup().roots.get(screen)?.root;
    conn.xfixes_query_version(5, 0).ok()?.reply().ok()?;
    let clipboard = conn
        .intern_atom(false, b"CLIPBOARD")
        .ok()?
        .reply()
        .ok()?
        .atom;
    conn.xfixes_select_selection_input(
        root,
        clipboard,
        xfixes::SelectionEventMask::SET_SELECTION_OWNER
            | xfixes::SelectionEventMask::SELECTION_WINDOW_DESTROY
            | xfixes::SelectionEventMask::SELECTION_CLIENT_CLOSE,
    )
    .ok()?
    .check()
    .ok()?;
    conn.flush().ok()?;

    let (tx, rx) = tokio::sync::watch::channel(0u64);
    std::thread::Builder::new()
        .name("klip-x11-watch".into())
        .spawn(move || {
            // Blocks inside the kernel until the X server sends something: zero idle cost.
            while let Ok(event) = conn.wait_for_event() {
                if matches!(event, Event::XfixesSelectionNotify(_)) {
                    tx.send_modify(|n| *n = n.wrapping_add(1));
                }
            }
        })
        .ok()?;
    Some(rx)
}

impl LinuxClipboardDriver {
    pub fn new(local_node: NodeId) -> Self {
        let env = detect_linux_environment();
        let clipboard = match Clipboard::new() {
            Ok(cb) => Mutex::new(Some(cb)),
            Err(e) => {
                eprintln!(
                    "[klip_platform] Warning: could not initialize native clipboard: {:?}",
                    e
                );
                Mutex::new(None)
            }
        };

        let echo_shield = EchoShield::new();
        if let Ok(mut guard) = clipboard.lock() {
            if let Some(cb) = guard.as_mut() {
                if let Ok(text) = cb.get_text() {
                    if !text.is_empty() {
                        let fp = compute_fingerprint(text.as_bytes(), &local_node);
                        echo_shield.init_baseline(fp);
                    }
                } else if let Ok(img) = cb.get_image() {
                    if !klip_diff::too_many_pixels(img.width as u32, img.height as u32) {
                        echo_shield.record_read_raw_image(img.width, img.height, &img.bytes);
                    }
                }
            }
        }

        Self {
            clipboard,
            env,
            echo_shield,
            local_node,
            changes: spawn_x11_change_watcher(),
            oversize_seen: Mutex::new(None),
            image_skip_until: Mutex::new(None),
        }
    }
}

pub fn detect_linux_environment() -> PlatformEnvironment {
    let session_type = env::var("XDG_SESSION_TYPE")
        .unwrap_or_default()
        .to_lowercase();
    let current_desktop = env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_lowercase();

    if session_type == "wayland" || env::var_os("WAYLAND_DISPLAY").is_some() {
        if current_desktop.contains("gnome") {
            PlatformEnvironment::LinuxGnomeMutter
        } else {
            PlatformEnvironment::LinuxWayland
        }
    } else if env::var("DISPLAY").is_ok() {
        PlatformEnvironment::LinuxX11
    } else {
        PlatformEnvironment::Generic
    }
}

impl ClipboardDriver for LinuxClipboardDriver {
    fn environment(&self) -> PlatformEnvironment {
        self.env
    }

    fn read_clip(&self) -> Result<Option<CapturedClip>, PlatformError> {
        let mut guard = self.clipboard.lock().unwrap();
        let cb = match guard.as_mut() {
            Some(cb) => cb,
            None => return Ok(None),
        };

        // Try reading text first
        let text_opt = cb.get_text().ok();
        if let Some(text) = text_opt {
            if !text.is_empty() {
                let bytes = text.into_bytes();
                let fp = compute_fingerprint(&bytes, &self.local_node);
                if self.echo_shield.should_suppress(&fp) {
                    return Ok(None);
                }
                return Ok(Some(CapturedClip {
                    content_type: ClipContentType::PlainTextUtf8,
                    data: bytes,
                    fingerprint: fp,
                }));
            }
        }

        // Try reading image (not right after an over-limit one: reading it costs a lot and a polling session would
        // do it ten times a second)
        let skip = *self.image_skip_until.lock().unwrap();
        if !image_read_allowed(std::time::Instant::now(), skip, self.changes.is_none()) {
            return Ok(None);
        }
        if let Ok(img) = cb.get_image() {
            // Would be refused by every receiver anyway: do not spend a PNG encode or BLAKE3 hash on it.
            if klip_diff::too_many_pixels(img.width as u32, img.height as u32) {
                let first = first_sight_of_oversize(
                    &mut self.oversize_seen.lock().unwrap(),
                    img.width as u32,
                    img.height as u32,
                );
                *self.image_skip_until.lock().unwrap() =
                    Some(std::time::Instant::now() + OVERSIZE_BACKOFF);
                if first {
                    eprintln!(
                        "[klip_platform] a copied image of {} x {} pixels is over the limit and is not synced",
                        img.width, img.height
                    );
                }
                return Ok(None);
            }
            // Quick check before expensive PNG deflate compression to eliminate 100ms polling thrash
            if self
                .echo_shield
                .should_suppress_raw_image(img.width, img.height, &img.bytes)
            {
                return Ok(None);
            }
            if let Ok(png_bytes) =
                klip_diff::rgba_to_png(img.width as u32, img.height as u32, &img.bytes)
            {
                if !png_bytes.is_empty() {
                    let fp = compute_fingerprint(&png_bytes, &self.local_node);
                    if self.echo_shield.should_suppress(&fp) {
                        return Ok(None);
                    }
                    self.echo_shield
                        .record_read_raw_image(img.width, img.height, &img.bytes);
                    return Ok(Some(CapturedClip {
                        content_type: ClipContentType::ImagePng,
                        data: png_bytes,
                        fingerprint: fp,
                    }));
                }
            }
        }

        Ok(None)
    }

    fn read_current_clip(&self) -> Result<Option<CapturedClip>, PlatformError> {
        let mut guard = self.clipboard.lock().unwrap();
        let cb = match guard.as_mut() {
            Some(cb) => cb,
            None => return Ok(None),
        };

        if let Ok(text) = cb.get_text() {
            if !text.is_empty() {
                let bytes = text.into_bytes();
                let fp = compute_fingerprint(&bytes, &self.local_node);
                return Ok(Some(CapturedClip {
                    content_type: ClipContentType::PlainTextUtf8,
                    data: bytes,
                    fingerprint: fp,
                }));
            }
        }

        if let Ok(img) = cb.get_image() {
            if !klip_diff::too_many_pixels(img.width as u32, img.height as u32) {
                if let Ok(png_bytes) =
                    klip_diff::rgba_to_png(img.width as u32, img.height as u32, &img.bytes)
                {
                    if !png_bytes.is_empty() {
                        let fp = compute_fingerprint(&png_bytes, &self.local_node);
                        return Ok(Some(CapturedClip {
                            content_type: ClipContentType::ImagePng,
                            data: png_bytes,
                            fingerprint: fp,
                        }));
                    }
                }
            }
        }

        Ok(None)
    }

    fn write_clip(&self, content_type: &ClipContentType, data: &[u8]) -> Result<(), PlatformError> {
        self.write_clip_flagged(content_type, data, false)
    }

    fn write_clip_flagged(
        &self,
        content_type: &ClipContentType,
        data: &[u8],
        sensitive: bool,
    ) -> Result<(), PlatformError> {
        let mut guard = self.clipboard.lock().unwrap();
        let cb = match guard.as_mut() {
            Some(cb) => cb,
            None => {
                return Err(PlatformError::BackendUnavailable(
                    "Clipboard backend uninitialized".to_string(),
                ))
            }
        };

        // The echo shield must know what the clipboard will hold *before* the write, or the change
        // event could be read as a new copy. It also must match what `read_clip` will see.
        match content_type {
            ClipContentType::PlainTextUtf8 | ClipContentType::CustomMime(_) => {
                let text = String::from_utf8_lossy(data);
                let fp = compute_fingerprint(text.as_bytes(), &self.local_node);
                self.echo_shield.record_injection(fp);
                use arboard::SetExtLinux;
                let mut op = cb.set();
                if sensitive {
                    op = op.exclude_from_history();
                }
                if let Err(e) = op.text(text) {
                    self.echo_shield.rollback_injection(&fp);
                    return Err(PlatformError::BackendUnavailable(e.to_string()));
                }
            }
            ClipContentType::HtmlContent => {
                let html = String::from_utf8_lossy(data);
                let fp = compute_fingerprint(html.as_bytes(), &self.local_node);
                self.echo_shield.record_injection(fp);
                use arboard::SetExtLinux;
                let mut op = cb.set();
                if sensitive {
                    op = op.exclude_from_history();
                }
                if let Err(e) = op.html(html.as_ref(), Some(html.as_ref())) {
                    self.echo_shield.rollback_injection(&fp);
                    return Err(PlatformError::BackendUnavailable(e.to_string()));
                }
            }
            ClipContentType::ImagePng | ClipContentType::ImageWebP => {
                let (width, height, rgba) =
                    klip_diff::png_to_rgba(data).map_err(PlatformError::BackendUnavailable)?;
                // `read_clip` re-encodes the pixels as PNG, so that is what must be remembered, not
                // the incoming bytes (a WebP, or a PNG from another encoder, would never match).
                let png = klip_diff::rgba_to_png(width, height, &rgba)
                    .map_err(PlatformError::BackendUnavailable)?;
                let fp = compute_fingerprint(&png, &self.local_node);
                self.echo_shield.record_injection(fp);
                self.echo_shield
                    .record_injected_raw_image(width as usize, height as usize, &rgba);
                use arboard::SetExtLinux;
                let mut op = cb.set();
                if sensitive {
                    op = op.exclude_from_history();
                }
                if let Err(e) = op.image(ImageData {
                    width: width as usize,
                    height: height as usize,
                    bytes: Cow::Owned(rgba),
                }) {
                    self.echo_shield.rollback_injection(&fp);
                    return Err(PlatformError::BackendUnavailable(e.to_string()));
                }
            }
        }

        Ok(())
    }

    fn echo_shield(&self) -> &EchoShield {
        &self.echo_shield
    }

    fn change_signal(&self) -> Option<tokio::sync::watch::Receiver<u64>> {
        self.changes.clone()
    }
}

/// After an over-limit image was seen, images are not read again for this long (text still is, every tick).
const OVERSIZE_BACKOFF: std::time::Duration = std::time::Duration::from_secs(2);

/// May the clipboard be asked for an image now? `skip_until` is set to the end of the backoff by `note_oversize`.
/// Only a polling session needs the pause: with X11 change events an image is read once per copy, and a new copy
/// must never be skipped (no further event would come for it).
fn image_read_allowed(
    now: std::time::Instant,
    skip_until: Option<std::time::Instant>,
    polling: bool,
) -> bool {
    !polling || skip_until.is_none_or(|until| now >= until)
}

#[cfg(test)]
mod oversize_tests {
    use super::{first_sight_of_oversize, image_read_allowed, OVERSIZE_BACKOFF};

    #[test]
    fn an_oversize_image_is_not_read_again_for_two_seconds_but_only_when_polling() {
        let t0 = std::time::Instant::now();
        let ms = std::time::Duration::from_millis;
        assert!(image_read_allowed(t0, None, true), "nothing seen yet: read");
        let until = Some(t0 + OVERSIZE_BACKOFF);
        assert!(!image_read_allowed(t0 + ms(100), until, true));
        assert!(!image_read_allowed(t0 + ms(1999), until, true));
        assert!(
            image_read_allowed(t0 + ms(2000), until, true),
            "after the backoff: look again"
        );
        assert!(
            image_read_allowed(t0 + ms(100), until, false),
            "with change events a new image copied right after an oversize one is still read"
        );
    }

    #[test]
    fn an_oversize_image_is_mentioned_once_per_size() {
        let mut last = None;
        assert!(first_sight_of_oversize(&mut last, 9000, 9000));
        assert!(!first_sight_of_oversize(&mut last, 9000, 9000));
        assert!(!first_sight_of_oversize(&mut last, 9000, 9000));
        assert!(
            first_sight_of_oversize(&mut last, 8000, 8000),
            "a different image is news"
        );
        assert!(
            first_sight_of_oversize(&mut last, 9000, 9000),
            "and coming back to the first is news again"
        );
    }
}
