// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

pub const AES_BLOCK_SZ: u32 = 0x10;

pub const AES_FIFO_SZ_WORDS: u32 = 0x10;

pub const AES_MAX_PAYLOAD_SZ: u32 = 0xffff0;

#[doc(alias = "AES_WRFIFO_COUNT")]
pub const fn aes_wrfifo_count(x: u32) -> u32 {
    x & 0x1f
}

#[doc(alias = "AES_RDFIFO_COUNT")]
pub const fn aes_rdfifo_count(x: u32) -> u32 {
    (x >> 5) & 0x1f
}

pub const AES_CCM_VERIFY_VALID: u32 = 1 << 21;

pub const AES_KEY_SCHEDULE_BUSY: u32 = 1 << 25;

pub const AES_BUSY: u32 = 1 << 31;

pub const AES_WRFIFO_FLUSH: u32 = 1 << 10;

pub const AES_RDFIFO_FLUSH: u32 = 1 << 11;

#[doc(alias = "AES_WRFIFO_DMA_SIZE")]
pub const fn aes_wrfifo_dma_size(x: u32) -> u32 {
    (x & 3) << 12
}

#[doc(alias = "AES_RDFIFO_DMA_SIZE")]
pub const fn aes_rdfifo_dma_size(x: u32) -> u32 {
    (x & 3) << 14
}

#[doc(alias = "AES_CCM_MAC_SIZE")]
pub const fn aes_ccm_mac_size(x: u32) -> u32 {
    ((x / 2 - 1) & 7) << 16
}

pub const AES_CCM_PASSTHROUGH: u32 = 1 << 19;

pub const AES_CCM_VERIFY_WRFIFO: u32 = 0 << 20;

pub const AES_CCM_VERIFY_MAC: u32 = 1 << 20;

pub const AES_KEY_SELECT: u32 = 1 << 24;

#[doc(alias = "AES_KEY_SLOT")]
pub const fn aes_key_slot(x: u32) -> u32 {
    (x & 3) << 26
}

#[doc(alias = "AES_MODE")]
pub const fn aes_mode(x: u32) -> u32 {
    (x & 3) << 28
}

pub const AES_IRQ_ENABLE: u32 = 1 << 30;

pub const AES_ENABLE: u32 = 1 << 31;

crate::c_enum! {
    pub enum AesWrfifoDmaSize {
        A16 = 0,
        A12 = 1,
        A8 = 2,
        A4 = 3,
    }
}

crate::c_enum! {
    pub enum AesRdfifoDmaSize {
        A4 = 0,
        A8 = 1,
        A12 = 2,
        A16 = 3,
    }
}

crate::c_enum! {
    pub enum AesKeySlot {
        Unk0 = 0,
        System = 1,
        Unk1 = 2,
        Nand = 3,
    }
}

crate::c_enum! {
    pub enum AesMode {
        CcmDecrypt = 0,
        CcmEncrypt = 1,
        Ctr = 2,
    }
}
