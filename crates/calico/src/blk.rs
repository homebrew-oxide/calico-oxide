// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Storage devices: a flash card with a DLDI driver, and the SD card slot and internal memory of
//! the DSi.
//!
//! The ARM7 runs the drivers. [`init`] has to be called on both processors.

use calico_abi::{
    mm::{MM_MAINRAM, arm9::MM_DTCM},
    packet::*,
};
use calico_hw::{mem::TRANSFER, shared_field};

pub use calico_abi::blk::*;

#[cfg(not(target_feature = "v5te"))]
mod arm7;
#[cfg(not(target_feature = "v5te"))]
use arm7 as imp;
#[cfg(not(target_feature = "v5te"))]
pub(crate) use arm7::shelter_dldi;
#[cfg(target_feature = "v5te")]
mod arm9;
#[cfg(target_feature = "v5te")]
use arm9 as imp;
#[cfg(target_feature = "v5te")]
pub use arm9::{DldiDump, dump_dldi, set_callback};

const SECTOR: usize = BLK_SECTOR_SZ as usize;

/// The device is missing, not initialized, or reported an error.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Error;

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("block device error")
    }
}

impl core::error::Error for Error {}

fn check(ok: bool) -> Result<(), Error> {
    if ok { Ok(()) } else { Err(Error) }
}

/// Starts to serve the devices, or waits until the ARM7 does.
#[doc(alias = "blkInit")]
pub fn init() {
    imp::init();
}

/// Whether the device exists, and has a card if it takes one.
#[doc(alias = "blkDevIsPresent")]
pub fn is_present(dev: BlkDevice) -> bool {
    imp::is_present(dev)
}

/// Prepares the device for transfers.
#[doc(alias = "blkDevInit")]
pub fn init_device(dev: BlkDevice) -> Result<(), Error> {
    imp::init_device(dev)
}

/// Size of an initialized device in sectors. `u32::MAX` for DLDI devices, whose size is unknown.
#[doc(alias = "blkDevGetSectorCount")]
pub fn sector_count(dev: BlkDevice) -> u32 {
    let dev = if dev == BlkDevice::TwlNandAes { BlkDevice::TwlNand } else { dev };
    shared_field!(TRANSFER, blkdev_sector_count[dev as usize]).read()
}

/// Reads as many sectors as fit into the buffer, which has to be a multiple of
/// [`BLK_SECTOR_SZ`] bytes.
///
/// Buffers in main RAM are fastest, aligned to 32 bytes on the ARM9 and to 4 bytes on the ARM7.
#[doc(alias = "blkDevReadSectors")]
pub fn read_sectors(dev: BlkDevice, first: u32, buffer: &mut [u8]) -> Result<(), Error> {
    check(buffer.len().is_multiple_of(SECTOR))?;
    imp::read_sectors(dev, first, buffer)
}

/// Writes sectors. The alignment matters as for [`read_sectors`], but 4 bytes are enough.
#[doc(alias = "blkDevWriteSectors")]
pub fn write_sectors(dev: BlkDevice, first: u32, buffer: &[u8]) -> Result<(), Error> {
    check(buffer.len().is_multiple_of(SECTOR))?;
    imp::write_sectors(dev, first, buffer)
}
