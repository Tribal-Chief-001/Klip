use serde::{Deserialize, Serialize};

/// ALPN of the clipboard sync protocol (paired peers only).
pub const SYNC_ALPN: &[u8] = b"klip/sync/1";
/// ALPN of the pairing protocol (open only while the host has a pairing window).
pub const PAIR_ALPN: &[u8] = b"klip/pair/1";

/// Upper bound for small control messages (pairing).
pub const MAX_CONTROL_BYTES: usize = 4096;
/// Hard cap on device names to keep UI/log output sane.
pub const MAX_DEVICE_NAME_CHARS: usize = 64;

#[derive(Serialize, Deserialize)]
pub(crate) struct PairRequest {
    pub secret: [u8; 16],
    pub device_name: String,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum PairReply {
    Accepted { device_name: String },
    Rejected { reason: String },
}

fn is_bidi_format(c: char) -> bool {
    matches!(
        c,
        '\u{061C}'
            | '\u{200E}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
    )
}

/// Strip control and BiDi characters, trim whitespace, and limit length of a peer-supplied display name.
pub(crate) fn sanitize_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control() && !is_bidi_format(*c))
        .collect();
    let trimmed: String = cleaned.trim().chars().take(MAX_DEVICE_NAME_CHARS).collect();
    let trimmed = trimmed.trim();
    if trimmed.is_empty() {
        "Unnamed device".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_control_and_limits() {
        assert_eq!(sanitize_name("Pixel\n\x1b[31m 8"), "Pixel[31m 8");
        assert_eq!(sanitize_name("   "), "Unnamed device");
        assert_eq!(
            sanitize_name(&"x".repeat(500)).chars().count(),
            MAX_DEVICE_NAME_CHARS
        );
    }
}

#[cfg(test)]
mod robustness {
    use super::*;
    use rand::{rngs::StdRng, Rng, RngCore, SeedableRng};

    #[test]
    fn random_pairing_messages_never_crash() {
        let mut rng = StdRng::seed_from_u64(0xFA12);
        for _ in 0..50_000 {
            let mut buf = vec![0u8; rng.gen_range(0..MAX_CONTROL_BYTES.min(400))];
            rng.fill_bytes(&mut buf);
            let _ = postcard::from_bytes::<PairRequest>(&buf);
            let _ = postcard::from_bytes::<PairReply>(&buf);
        }
    }
}
