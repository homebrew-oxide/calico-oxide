// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! SD card slot and internal memory of the DSi. In DS mode, everything here fails.

use crate::dsi_only::twlblk as imp;
use calico_dev::tmio::Error;

/// Always `true`, because the slot is not checked.
#[doc(alias = "twlSdIsInserted")]
pub fn sd_is_inserted() -> bool {
    true
}

dsi_gates! {
    /// Starts the controller. Returns `false` if the program has no access to it.
    #[doc(alias = "twlblkInit")]
    pub fn init() -> bool {
        imp::init()
    } else { false }

    /// Sets the last word of the key that encrypts the internal memory. Does nothing in DS mode.
    ///
    /// The system sets up the rest of the key, but not this word, and this library does not contain
    /// it. Without it, [`nand_read_sectors_aes`] and [`nand_write_sectors_aes`] fail.
    pub fn set_nand_key_word(word: u32) {
        imp::set_nand_key_word(word)
    } else {}

    pub(crate) fn has_nand_key() -> bool {
        imp::has_nand_key()
    } else { false }

    /// Prepares the SD card, unless this happened before.
    #[doc(alias = "twlSdInit")]
    pub fn sd_init() -> Result<(), Error> {
        imp::sd_init()
    } else { Err(Error::INVALID_REQUEST) }

    /// Reads as many sectors as fit into the buffer.
    #[doc(alias = "twlSdReadSectors")]
    pub fn sd_read_sectors(first: u32, buffer: &mut [u8]) -> Result<(), Error> {
        imp::sd_read_sectors(first, buffer)
    } else { Err(Error::INVALID_REQUEST) }

    #[doc(alias = "twlSdWriteSectors")]
    pub fn sd_write_sectors(first: u32, buffer: &[u8]) -> Result<(), Error> {
        imp::sd_write_sectors(first, buffer)
    } else { Err(Error::INVALID_REQUEST) }

    /// Prepares the internal memory, unless this happened before.
    #[doc(alias = "twlNandInit")]
    pub fn nand_init() -> Result<(), Error> {
        imp::nand_init()
    } else { Err(Error::INVALID_REQUEST) }

    /// Reads sectors as they are stored, which is encrypted for the most part.
    #[doc(alias = "twlNandReadSectors")]
    pub fn nand_read_sectors(first: u32, buffer: &mut [u8]) -> Result<(), Error> {
        imp::nand_read_sectors(first, buffer)
    } else { Err(Error::INVALID_REQUEST) }

    #[doc(alias = "twlNandWriteSectors")]
    pub fn nand_write_sectors(first: u32, buffer: &[u8]) -> Result<(), Error> {
        imp::nand_write_sectors(first, buffer)
    } else { Err(Error::INVALID_REQUEST) }

    /// Reads and decrypts sectors. The buffer has to be aligned to 4 bytes.
    #[doc(alias = "twlNandReadSectorsAes")]
    pub fn nand_read_sectors_aes(first: u32, buffer: &mut [u8]) -> Result<(), Error> {
        imp::nand_read_sectors_aes(first, buffer)
    } else { Err(Error::INVALID_REQUEST) }

    /// Encrypts and writes sectors. The buffer has to be aligned to 4 bytes.
    #[doc(alias = "twlNandWriteSectorsAes")]
    pub fn nand_write_sectors_aes(first: u32, buffer: &[u8]) -> Result<(), Error> {
        imp::nand_write_sectors_aes(first, buffer)
    } else { Err(Error::INVALID_REQUEST) }
}
