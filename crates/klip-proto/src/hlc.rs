use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

/// 32-byte unique node identifier (typically Ed25519 public key).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NodeId(pub [u8; 32]);

impl NodeId {
    pub const ZERO: Self = Self([0u8; 32]);

    pub fn new(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    pub fn to_hex(&self) -> String {
        let mut hex = String::with_capacity(64);
        for b in self.0 {
            hex.push_str(&format!("{:02x}", b));
        }
        hex
    }

    /// Human-comparable fingerprint of the key (e.g. `K7QM-2XPA-9DTF`), derived from the first
    /// 6 bytes (48 bits) of BLAKE3(key) encoded as 12 Base32 characters (two 5-bit slices per byte
    /// overlap on bits 3-4 for backwards compatibility with existing paired devices). Meant for
    /// eyeballing two screens, not as a security boundary by itself.
    pub fn fingerprint(&self) -> String {
        const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
        let digest = blake3::hash(&self.0);
        let bytes = digest.as_bytes();
        let mut out = String::new();
        for (i, b) in bytes.iter().take(6).enumerate() {
            if i > 0 && i % 2 == 0 {
                out.push('-');
            }
            out.push(ALPHABET[(*b & 31) as usize] as char);
            out.push(ALPHABET[((*b >> 3) & 31) as usize] as char);
        }
        out
    }

    pub fn short_id(&self) -> String {
        let hex = self.to_hex();
        format!("{}...{}", &hex[..6], &hex[hex.len() - 4..])
    }
}

impl std::fmt::Debug for NodeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "NodeId({})", self.short_id())
    }
}

impl std::fmt::Display for NodeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.short_id())
    }
}

/// Hybrid Logical Clock (HLC) tracking causality and monotonic time.
/// HLC = <physical_time_ms, logical_counter, node_id>
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HybridLogicalClock {
    pub physical_time_ms: u64,
    pub logical_counter: u32,
    pub node_id: NodeId,
}

impl HybridLogicalClock {
    pub fn new(node_id: NodeId) -> Self {
        let now = current_time_ms();
        Self {
            physical_time_ms: now,
            logical_counter: 0,
            node_id,
        }
    }

    /// Advance clock on sending or local event.
    pub fn send_event(&mut self) -> Self {
        let now = current_time_ms();
        if now > self.physical_time_ms {
            self.physical_time_ms = now;
            self.logical_counter = 0;
        } else if self.logical_counter == u32::MAX {
            self.physical_time_ms = self.physical_time_ms.saturating_add(1);
            self.logical_counter = 0;
        } else {
            self.logical_counter += 1;
        }
        *self
    }

    /// Like [`Self::recv_event`] but refuses remote timestamps further in the future than
    /// `max_drift_ms`. Without this bound a peer with a wrong (or malicious) far-future clock
    /// would drag every device's clock forward and win last-write-wins forever.
    pub fn recv_event_bounded(
        &mut self,
        remote: &HybridLogicalClock,
        max_drift_ms: u64,
    ) -> Result<Self, ClockDrift> {
        let now = current_time_ms();
        if remote.physical_time_ms > now.saturating_add(max_drift_ms) {
            return Err(ClockDrift {
                ahead_ms: remote.physical_time_ms - now,
            });
        }
        Ok(self.recv_event(remote))
    }

    /// Advance clock on receiving a remote message's HLC (preserving strict HLC causality).
    pub fn recv_event(&mut self, remote: &HybridLogicalClock) -> Self {
        let now = current_time_ms();
        let mut max_physical = self.physical_time_ms.max(remote.physical_time_ms).max(now);

        let base_logical =
            if max_physical == self.physical_time_ms && max_physical == remote.physical_time_ms {
                Some(self.logical_counter.max(remote.logical_counter))
            } else if max_physical == self.physical_time_ms {
                Some(self.logical_counter)
            } else if max_physical == remote.physical_time_ms {
                Some(remote.logical_counter)
            } else {
                None
            };

        self.logical_counter = match base_logical {
            None => 0,
            Some(u32::MAX) => {
                max_physical = max_physical.saturating_add(1);
                0
            }
            Some(c) => c + 1,
        };

        self.physical_time_ms = max_physical;
        *self
    }
}

impl PartialOrd for HybridLogicalClock {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for HybridLogicalClock {
    fn cmp(&self, other: &Self) -> Ordering {
        match self.physical_time_ms.cmp(&other.physical_time_ms) {
            Ordering::Equal => match self.logical_counter.cmp(&other.logical_counter) {
                Ordering::Equal => self.node_id.cmp(&other.node_id),
                ord => ord,
            },
            ord => ord,
        }
    }
}

/// A remote clock is further ahead of ours than the allowed drift.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockDrift {
    pub ahead_ms: u64,
}

fn current_time_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hlc_monotonicity() {
        let node_a = NodeId::new([1u8; 32]);
        let mut clock_a = HybridLogicalClock::new(node_a);

        let t1 = clock_a.send_event();
        let t2 = clock_a.send_event();
        assert!(t2 > t1);

        let node_b = NodeId::new([2u8; 32]);
        let mut clock_b = HybridLogicalClock::new(node_b);
        let t3 = clock_b.recv_event(&t2);
        assert!(t3 > t2);
    }

    #[test]
    fn bounded_receive_rejects_far_future_clocks() {
        let mut local = HybridLogicalClock::new(NodeId::new([1u8; 32]));
        let before = local;
        let mut evil = HybridLogicalClock::new(NodeId::new([2u8; 32]));
        evil.physical_time_ms += 3_600_000; // one hour ahead
        let err = local.recv_event_bounded(&evil, 60_000).unwrap_err();
        assert!(err.ahead_ms > 3_000_000);
        assert_eq!(
            local, before,
            "a rejected timestamp must not move our clock"
        );
        // A slightly-ahead peer (within tolerance) is accepted and preserves HLC causality.
        let mut near = HybridLogicalClock::new(NodeId::new([3u8; 32]));
        near.physical_time_ms += 5_000;
        let res = local.recv_event_bounded(&near, 60_000).unwrap();
        assert!(
            res > near,
            "accepted remote clock must advance local HLC strictly past remote to preserve causality"
        );
        let follow = local.send_event();
        assert!(follow > res && follow > near);
    }

    #[test]
    fn hlc_logical_counter_rolls_over_without_saturating() {
        let node = NodeId::new([1u8; 32]);
        let future_ms = current_time_ms() + 10_000;
        let mut local = HybridLogicalClock {
            physical_time_ms: future_ms,
            logical_counter: u32::MAX,
            node_id: node,
        };
        let next = local.send_event();
        assert!(next.physical_time_ms > future_ms);
        assert_eq!(next.logical_counter, 0);

        let remote = HybridLogicalClock {
            physical_time_ms: next.physical_time_ms + 5_000,
            logical_counter: u32::MAX,
            node_id: NodeId::new([2u8; 32]),
        };
        let after_recv = local.recv_event(&remote);
        assert!(after_recv > remote);
        assert_eq!(after_recv.physical_time_ms, remote.physical_time_ms + 1);
        assert_eq!(after_recv.logical_counter, 0);
    }

    #[test]
    fn fingerprint_is_stable_and_distinct() {
        let a = NodeId::new([1u8; 32]);
        let b = NodeId::new([2u8; 32]);
        assert_eq!(a.fingerprint(), a.fingerprint());
        assert_ne!(a.fingerprint(), b.fingerprint());
        assert_eq!(a.fingerprint().len(), 14); // XXXX-XXXX-XXXX
    }

    #[test]
    fn test_hlc_lww_ordering() {
        let n1 = NodeId::new([1u8; 32]);
        let n2 = NodeId::new([2u8; 32]);

        let h1 = HybridLogicalClock {
            physical_time_ms: 1000,
            logical_counter: 0,
            node_id: n1,
        };
        let h2 = HybridLogicalClock {
            physical_time_ms: 1000,
            logical_counter: 0,
            node_id: n2,
        };
        // Deterministic tie-breaker by node_id
        assert!(h2 > h1);
    }
}
