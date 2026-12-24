// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Protocols of the devices in the Nintendo DS and DSi: SD and SDIO cards, FAT volumes, flash card
//! drivers and wireless networking.
//!
//! Nothing here touches the hardware. Drivers provide it through traits like [`tmio::Host`].

#![no_std]
#![forbid(unsafe_code)]
// Hardware names are kept as they are, and zero-valued fields are spelled out like the others.
#![allow(clippy::identity_op, clippy::erasing_op)]

#[cfg(test)]
extern crate std;

pub mod ar6k;
pub mod dldi;
mod dsi_only;
pub mod fat;
pub mod fugu;
pub mod mwl;
pub mod netbuf;
pub mod tmio;
pub mod wire;
pub mod wlan;
pub mod wpa;

pub use dsi_only::{aes, sdio, sdmmc, sha1};
