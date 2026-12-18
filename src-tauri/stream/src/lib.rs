//! Rift Switch's game stream, from one PC straight to up to three friends.
//!
//! - [`cap`]: Windows Graphics Capture of the game window only, NV12 on the GPU's video processor, the GPU's
//!   hardware encoder (AV1, else H.264) through Media Foundation – the frames never leave the GPU until encoded.
//! - [`net`]: a room code; the PeerJS cloud server introduces host and viewers, then WebRTC (str0m) carries the
//!   picture directly. No server of ours, no TURN.
//! - [`rate`]: the encoder's bit rate follows the viewers' connections (their loss and round trip).
//! - [`sound`]: the game's own sound (process loopback, nothing else on the PC), Opus, as a second track.
//!
//! The game is only looked at: the same capture OBS offers, no memory, no input.

pub mod cap;
pub mod net;
pub mod rate;
pub mod sound;

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64};
use std::sync::Mutex;

/// What the capture side and the network side share.
#[derive(Default)]
pub struct Shared {
    /// A viewer needs a key frame (joined, or its decoder asked).
    pub want_key: AtomicBool,
    /// The bit rate the encoder should use, in bit/s (set by the network side from the viewers' connections).
    pub bitrate: AtomicU32,
    /// End everything.
    pub stop: AtomicBool,
    /// A game is being captured (else the viewers see "waiting for the next game").
    pub live: AtomicBool,
    /// The game's sound goes to the viewers (the host can switch it at any time).
    pub sound: AtomicBool,
    /// Viewers connected now.
    pub viewers: AtomicU64,
    /// The viewers as the host's window lists them.
    pub list: Mutex<Vec<net::ViewerInfo>>,
    /// The host's own game: its id and the team (100, 200; 0: unknown), so a viewer in the same game on the other
    /// team sees nothing.
    pub game: Mutex<Option<net::GameTag>>,
}
