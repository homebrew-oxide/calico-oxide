// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

pub const SPICNT_BUSY: u32 = 1 << 7;

#[doc(alias = "SPICNT_DEVICE")]
pub const fn spicnt_device(x: u32) -> u32 {
    (x & 3) << 8
}

pub const SPICNT_HOLD: u32 = 1 << 11;

pub const SPICNT_IRQ_ENABLE: u32 = 1 << 14;

pub const SPICNT_ENABLE: u32 = 1 << 15;

crate::c_enum! {
    pub enum SpiBaudrate {
        Mhz4 = 0,
        Mhz2 = 1,
        Mhz1 = 2,
        Khz512 = 3,
        /// DSi-only
        Mhz8 = 4,
    }
}

crate::c_enum! {
    pub enum SpiDevice {
        PMIC = 0,
        NVRAM = 1,
        TSC = 2,
    }
}
