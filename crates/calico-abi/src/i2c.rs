// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

crate::c_enum! {
    pub enum I2cDevice {
        CAM0 = 0x7a,
        CAM1 = 0x78,
        UNK1 = 0xa0,
        UNK2 = 0xe0,
        MCU = 0x4a,
        UNK3 = 0x40,
        GPIO = 0x90,
    }
}
