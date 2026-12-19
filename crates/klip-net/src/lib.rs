//! Klip networking on top of iroh (QUIC, mutual authentication by Ed25519 device key).
//!
//! Security model
//! - A device is identified by its Ed25519 public key (`EndpointId`). QUIC/TLS 1.3 with raw
//!   public keys authenticates both sides, so no application-layer re-encryption is needed.
//! - Only *paired* peers may open a sync connection. Anyone else is closed immediately.
//! - Pairing uses a short-lived, 128-bit secret carried out-of-band (QR/ticket) and must be
//!   approved on the host before the peer is trusted; the secret stays active on decline or timeout
//!   until accepted, cancelled, or expired.
//! - Sync is online-only by design: there is no mailbox or store-and-forward.

mod error;
pub mod file;
mod node;
mod proto;
mod ticket;

pub use error::NetError;
pub use node::{
    ClipAck, ClipOutcome, FileConnection, FileStreams, KlipNode, NetConfig, NetEvent, PairDecision,
    PeerRecord, PeerStatus, RelayChoice,
};
pub use proto::{MAX_CONTROL_BYTES, PAIR_ALPN, SYNC_ALPN};
pub use ticket::{PairingTicket, TICKET_PREFIX};

pub use iroh::endpoint::{RecvStream, SendStream};
pub use iroh::{EndpointAddr, EndpointId};
