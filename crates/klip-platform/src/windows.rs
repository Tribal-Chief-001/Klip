use crate::driver::{
    CapturedClip, ClipboardDriver, EchoShield, PlatformEnvironment, PlatformError,
};
use arboard::{Clipboard, ImageData};
use klip_proto::clip::{compute_fingerprint, ClipContentType};
use klip_proto::hlc::NodeId;
use std::borrow::Cow;
use std::sync::Mutex;
use std::thread::sleep;
use std::time::Duration;

pub const MAX_OPEN_CLIPBOARD_RETRIES: u32 = 5;
pub const INITIAL_BACKOFF_MS: u64 = 10;

pub struct WindowsClipboardDriver {
    clipboard: Mutex<Option<Clipboard>>,
    echo_shield: EchoShield,
    local_node: NodeId,
}

impl WindowsClipboardDriver {
    pub fn new(local_node: NodeId) -> Self {
        let clipboard = Mutex::new(Clipboard::new().ok());
        let echo_shield = EchoShield::new();
        if let Ok(mut guard) = clipboard.lock() {
            if let Some(cb) = guard.as_mut() {
                if let Ok(text) = cb.get_text() {
                    if !text.is_empty() {
                        echo_shield
                            .init_baseline(compute_fingerprint(text.as_bytes(), &local_node));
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
            echo_shield,
            local_node,
        }
    }

    /// Execute clipboard operation with exponential backoff ONLY for transient Win32 OpenClipboard contention.
    fn with_retry<F, R>(&self, mut f: F) -> Result<R, PlatformError>
    where
        F: FnMut(&mut Clipboard) -> Result<R, arboard::Error>,
    {
        let mut backoff = INITIAL_BACKOFF_MS;
        let mut guard = self.clipboard.lock().unwrap_or_else(|e| e.into_inner());
        let cb = match guard.as_mut() {
            Some(cb) => cb,
            None => {
                return Err(PlatformError::BackendUnavailable(
                    "Windows clipboard uninitialized".into(),
                ))
            }
        };

        for attempt in 0..MAX_OPEN_CLIPBOARD_RETRIES {
            match f(cb) {
                Ok(res) => return Ok(res),
                Err(arboard::Error::ClipboardOccupied) => {
                    if attempt == MAX_OPEN_CLIPBOARD_RETRIES - 1 {
                        return Err(PlatformError::ClipboardBusy);
                    }
                    sleep(Duration::from_millis(backoff));
                    backoff = (backoff * 2).min(100);
                }
                Err(e) => return Err(PlatformError::BackendUnavailable(e.to_string())),
            }
        }

        Err(PlatformError::ClipboardBusy)
    }
}

/// True when a Windows password manager / privacy tool marked the current clipboard entry
/// as excluded from clipboard viewers, monitors, history, or cloud sync.
fn windows_clipboard_is_concealed() -> bool {
    let ignore_formats = [
        "Clipboard Viewer Ignore",
        "ExcludeClipboardContentFromMonitorProcessing",
    ];
    for name in ignore_formats {
        if let Some(fmt_id) = clipboard_win::register_format(name) {
            if clipboard_win::is_format_avail(fmt_id.get()) {
                return true;
            }
        }
    }
    let zero_flag_formats = ["CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"];
    for name in zero_flag_formats {
        if let Some(fmt_id) = clipboard_win::register_format(name) {
            if clipboard_win::is_format_avail(fmt_id.get()) {
                if clipboard_win::raw::open().is_ok() {
                    let mut buf = [0u8; 4];
                    let is_zero = clipboard_win::raw::get(fmt_id.get(), &mut buf)
                        .is_ok_and(|n| n >= 4 && u32::from_ne_bytes(buf) == 0);
                    let _ = clipboard_win::raw::close();
                    if is_zero {
                        return true;
                    }
                }
            }
        }
    }
    false
}

impl ClipboardDriver for WindowsClipboardDriver {
    fn environment(&self) -> PlatformEnvironment {
        PlatformEnvironment::Windows
    }

    fn read_clip(&self) -> Result<Option<CapturedClip>, PlatformError> {
        if windows_clipboard_is_concealed() {
            return Ok(None);
        }
        let text_res = self.with_retry(|cb| cb.get_text());
        if let Ok(text) = text_res {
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

        let img_res = self.with_retry(|cb| cb.get_image());
        if let Ok(img) = img_res {
            if klip_diff::too_many_pixels(img.width as u32, img.height as u32) {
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
        let text_res = self.with_retry(|cb| cb.get_text());
        if let Ok(text) = text_res {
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

        let img_res = self.with_retry(|cb| cb.get_image());
        if let Ok(img) = img_res {
            if klip_diff::too_many_pixels(img.width as u32, img.height as u32) {
                return Ok(None);
            }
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
        match content_type {
            ClipContentType::PlainTextUtf8 | ClipContentType::CustomMime(_) => {
                let text = String::from_utf8_lossy(data);
                let fp = compute_fingerprint(text.as_bytes(), &self.local_node);
                self.echo_shield.record_injection(fp);
                let res = self.with_retry(|cb| {
                    use arboard::SetExtWindows;
                    let mut op = cb.set();
                    if sensitive {
                        op = op
                            .exclude_from_monitoring()
                            .exclude_from_cloud()
                            .exclude_from_history();
                    }
                    op.text(text.as_ref())
                });
                if res.is_err() {
                    self.echo_shield.rollback_injection(&fp);
                    return res;
                }
                if sensitive {
                    set_windows_privacy_formats();
                }
            }
            ClipContentType::HtmlContent => {
                let html = String::from_utf8_lossy(data);
                let fp = compute_fingerprint(html.as_bytes(), &self.local_node);
                self.echo_shield.record_injection(fp);
                let res = self.with_retry(|cb| {
                    use arboard::SetExtWindows;
                    let mut op = cb.set();
                    if sensitive {
                        op = op
                            .exclude_from_monitoring()
                            .exclude_from_cloud()
                            .exclude_from_history();
                    }
                    op.html(html.as_ref(), Some(html.as_ref()))
                });
                if res.is_err() {
                    self.echo_shield.rollback_injection(&fp);
                    return res;
                }
                if sensitive {
                    set_windows_privacy_formats();
                }
            }
            ClipContentType::ImagePng | ClipContentType::ImageWebP => {
                let (width, height, rgba) =
                    klip_diff::png_to_rgba(data).map_err(PlatformError::BackendUnavailable)?;
                let png = klip_diff::rgba_to_png(width, height, &rgba)
                    .map_err(PlatformError::BackendUnavailable)?;
                let fp = compute_fingerprint(&png, &self.local_node);
                self.echo_shield.record_injection(fp);
                self.echo_shield
                    .record_injected_raw_image(width as usize, height as usize, &rgba);
                let res = self.with_retry(|cb| {
                    use arboard::SetExtWindows;
                    let mut op = cb.set();
                    if sensitive {
                        op = op
                            .exclude_from_monitoring()
                            .exclude_from_cloud()
                            .exclude_from_history();
                    }
                    op.image(ImageData {
                        width: width as usize,
                        height: height as usize,
                        bytes: Cow::Borrowed(&rgba),
                    })
                });
                if res.is_err() {
                    self.echo_shield.rollback_injection(&fp);
                    return res;
                }
                if sensitive {
                    set_windows_privacy_formats();
                }
            }
        }

        Ok(())
    }

    fn echo_shield(&self) -> &EchoShield {
        &self.echo_shield
    }
}

fn set_windows_privacy_formats() {
    let formats = [
        "Clipboard Viewer Ignore",
        "ExcludeClipboardContentFromMonitorProcessing",
    ];
    // Never call GetClipboardOwner() here: another app may have replaced the clipboard in the gap.
    if clipboard_win::raw::open().is_ok() {
        for name in formats {
            if let Some(fmt_id) = clipboard_win::register_format(name) {
                let _ = clipboard_win::raw::set_without_clear(fmt_id.get(), &[0u8; 4]);
            }
        }
        let _ = clipboard_win::raw::close();
    }
}
