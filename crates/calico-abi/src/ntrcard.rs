// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

pub const NTRCARD_SECTOR_SZ: u32 = 0x200;

#[doc(alias = "NTRCARD_CNT_SPI_BAUD")]
pub const fn ntrcard_cnt_spi_baud(n: u32) -> u32 {
    n & 3
}

pub const NTRCARD_CNT_SPI_HOLD: u32 = 1 << 6;

pub const NTRCARD_CNT_SPI_BUSY: u32 = 1 << 7;

pub const NTRCARD_CNT_MODE_ROM: u32 = 0 << 13;

pub const NTRCARD_CNT_MODE_SPI: u32 = 1 << 13;

pub const NTRCARD_CNT_TX_IE: u32 = 1 << 14;

pub const NTRCARD_CNT_ENABLE: u32 = 1 << 15;

#[doc(alias = "NTRCARD_ROMCNT_GAP1_LEN")]
pub const fn ntrcard_romcnt_gap1_len(n: u32) -> u32 {
    n & 0x1fff
}

pub const NTRCARD_ROMCNT_ENCR_DATA: u32 = 1 << 13;

pub const NTRCARD_ROMCNT_ENCR_ENABLE: u32 = 1 << 14;

pub const NTRCARD_ROMCNT_SEED_APPLY: u32 = 1 << 15;

#[doc(alias = "NTRCARD_ROMCNT_GAP2_LEN")]
pub const fn ntrcard_romcnt_gap2_len(n: u32) -> u32 {
    (n & 0x3f) << 16
}

pub const NTRCARD_ROMCNT_ENCR_CMD: u32 = 1 << 22;

pub const NTRCARD_ROMCNT_DATA_READY: u32 = 1 << 23;

#[doc(alias = "NTRCARD_ROMCNT_BLK_SIZE")]
pub const fn ntrcard_romcnt_blk_size(n: u32) -> u32 {
    (n & 7) << 24
}

pub const NTRCARD_ROMCNT_CLK_DIV_5: u32 = 0 << 27;

pub const NTRCARD_ROMCNT_CLK_DIV_8: u32 = 1 << 27;

pub const NTRCARD_ROMCNT_CLK_GAP_ON: u32 = 1 << 28;

pub const NTRCARD_ROMCNT_NO_RESET: u32 = 1 << 29;

pub const NTRCARD_ROMCNT_WRITE: u32 = 1 << 30;

pub const NTRCARD_ROMCNT_START: u32 = 1 << 31;

pub const NTRCARD_ROMCNT_BUSY: u32 = NTRCARD_ROMCNT_START;

crate::c_enum! {
    pub enum NtrCardSpiBaud {
        Mhz4 = 0,
        Mhz2 = 1,
        Mhz1 = 2,
        Khz512 = 3,
    }
}

crate::c_enum! {
    pub enum NtrCardBlkSize {
        Bytes0 = 0,
        Bytes0x200 = 1,
        Bytes0x400 = 2,
        Bytes0x800 = 3,
        Bytes0x1000 = 4,
        Bytes0x2000 = 5,
        Bytes0x4000 = 6,
        Bytes4 = 7,
    }
}
#[allow(non_upper_case_globals)]
impl NtrCardBlkSize {
    pub const Sector: Self = Self::Bytes0x200;
}

crate::c_enum! {
    pub enum NtrCardMode {
        /// Uninitialized/undefined
        None = 0,
        /// Initialization/Unencrypted Load mode (unencrypted commands and data)
        Init = 1,
        /// Secure Area Load mode (Blowfish-encrypted commands, unencrypted or PNG-encrypted data)
        Secure = 2,
        /// Main Data Load mode (PNG-encrypted commands and data)
        Main = 3,
    }
}

crate::c_enum! {
    pub enum NtrCardCmd {
        Init = 0x9f,
        InitGetChipId = 0x90,
        InitRomRead = 0,
        InitEnterSecureNtr = 0x3c,
        InitEnterSecureTwl = 0x3d,
        SecurePngOn = 4,
        SecurePngOff = 6,
        SecureGetChipId = 1,
        SecureReadBlock = 2,
        SecureEnterMain = 0xa,
        MainGetChipId = 0xb8,
        MainRomRead = 0xb7,
        MainGetStatus = 0xd6,
        MainRomRefresh = 0xb5,
    }
}
