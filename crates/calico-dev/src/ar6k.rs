// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Atheros AR6002, AR6013 and AR6014, the wireless hardware of the DSi.
//!
//! The chip runs a firmware that the system loads before it starts a program. The driver only
//! restarts it. [`Device`] sends commands and packets from any thread, and [`Receiver`] handles
//! what comes back in a thread of its own.

use crate::tmio;

pub use crate::dsi_only::ar6k::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    Host(tmio::Error),
    /// The card is a different one.
    UnknownCard,
    ResetFailed,
    /// The chip did not answer in time.
    Timeout,
    /// The chip sent something that makes no sense.
    Protocol,
    /// A service of the chip is not available.
    Service(Ar6kHtcSrvStatus),
    /// The packet is too large or has not enough headroom.
    InvalidPacket,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Host(error) => core::fmt::Display::fmt(error, f),
            Self::UnknownCard => f.write_str("unknown wireless chip"),
            Self::ResetFailed => f.write_str("cannot restart the wireless chip"),
            Self::Timeout => f.write_str("the wireless chip does not answer"),
            Self::Protocol => f.write_str("unexpected data from the wireless chip"),
            Self::Service(status) => {
                write!(f, "service of the wireless chip not available: {status:?}")
            }
            Self::InvalidPacket => {
                f.write_str("the packet is too large or has not enough headroom")
            }
        }
    }
}

impl core::error::Error for Error {}

impl From<tmio::Error> for Error {
    fn from(error: tmio::Error) -> Self {
        Self::Host(error)
    }
}

calico_abi::c_enum! {
    pub enum Ar6kHtcSrvStatus {
        Success = 0,
        NotFound = 1,
        Failed = 2,
        NoResources = 3,
        NoMoreEp = 4,
    }
}
