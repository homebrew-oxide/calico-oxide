// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Key negotiation of WPA2 networks with a pre-shared key.
//!
//! Networks that use TKIP are not supported, because that needs HMAC-MD5 and RC4.

pub use crate::dsi_only::wpa::*;

/// Why the supplicant ignored a frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WpaError {
    Truncated,
    /// The frame does not belong to the negotiation of a key.
    Unexpected,
    /// The network uses TKIP.
    Unsupported,
    InvalidMic,
    /// An old frame came again.
    Replay,
    InvalidNonce,
    InvalidKeyData,
    /// There was no buffer for the reply.
    OutOfMemory,
}

impl core::fmt::Display for WpaError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Truncated => "the frame is too short",
            Self::Unexpected => "the frame does not belong to the negotiation of a key",
            Self::Unsupported => "the network uses TKIP",
            Self::InvalidMic => "the frame has a wrong checksum",
            Self::Replay => "an old frame came again",
            Self::InvalidNonce => "the access point changed its nonce",
            Self::InvalidKeyData => "invalid key data",
            Self::OutOfMemory => "no buffer for the reply",
        })
    }
}

impl core::error::Error for WpaError {}
