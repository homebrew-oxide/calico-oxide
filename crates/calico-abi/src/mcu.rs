// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

/// Depressed prior to a period of time = Reset request
pub const MCU_IRQ_PWRBTN_RESET: u32 = 1 << 0;

/// Held down for a period of time = Shutdown request
pub const MCU_IRQ_PWRBTN_SHUTDOWN: u32 = 1 << 1;

/// Begin pressing
pub const MCU_IRQ_PWRBTN_BEGIN: u32 = 1 << 3;

pub const MCU_IRQ_BATTERY_EMPTY: u32 = 1 << 4;

pub const MCU_IRQ_BATTERY_LOW: u32 = 1 << 5;

pub const MCU_IRQ_VOLBTN: u32 = 1 << 6;

crate::c_enum! {
    pub enum McuRegister {
        Version = 0,
        Unk01 = 1,
        Unk02 = 2,
        IrqFlags = 0x10,
        DoReset = 0x11,
        Config = 0x12,
        BatteryState = 0x20,
        BatteryUnk = 0x21,
        WifiLed = 0x30,
        CamLed = 0x31,
        VolumeLevel = 0x40,
        BacklightLevel = 0x41,
        Unk60 = 0x60,
        Unk61 = 0x61,
        Unk62 = 0x62,
        PowerLed = 0x63,
        User0 = 0x70,
        User1 = 0x71,
        User2 = 0x72,
        User3 = 0x73,
        User4 = 0x74,
        User5 = 0x75,
        User6 = 0x76,
        User7 = 0x77,
        PwrBtnTapDelay = 0x80,
        PwrBtnHoldDelay = 0x81,
    }
}
#[allow(non_upper_case_globals)]
impl McuRegister {
    pub const WarmbootFlag: Self = Self::User0;
}

crate::c_enum! {
    pub enum McuPwrBtnState {
        Normal = 0,
        Begin = 1,
        Reset = 2,
        Shutdown = 3,
    }
}
