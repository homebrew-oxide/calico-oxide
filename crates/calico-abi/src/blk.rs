// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

/// Size of a sector in bytes.
pub const BLK_SECTOR_SZ: u32 = 512;
/// Size of a sector in words.
pub const BLK_SECTOR_SZ_WORDS: u32 = BLK_SECTOR_SZ / 4;

crate::c_enum! {
    pub enum BlkDevice {
        /// DLDI device
        Dldi = 0,
        /// DSi SD card device
        TwlSdCard = 1,
        /// DSi system memory (raw sector access)
        TwlNand = 2,
        /// DSi system memory (transparent encryption)
        TwlNandAes = 3,
    }
}
