// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

pub const RTC_STATUS1_RESET: u32 = 1 << 0;

pub const RTC_STATUS1_12HRS: u32 = 0 << 1;

pub const RTC_STATUS1_24HRS: u32 = 1 << 1;

pub const RTC_STATUS1_USER0: u32 = 1 << 2;

pub const RTC_STATUS1_USER1: u32 = 1 << 3;

pub const RTC_STATUS1_INT1: u32 = 1 << 4;

pub const RTC_STATUS1_INT2: u32 = 1 << 5;

pub const RTC_STATUS1_BLD: u32 = 1 << 6;

pub const RTC_STATUS1_POC: u32 = 1 << 7;

#[doc(alias = "RTC_STATUS2_INT1_MODE")]
pub const fn rtc_status2_int1_mode(x: u32) -> u32 {
    x & 0xf
}

pub const RTC_STATUS2_USER2: u32 = 1 << 4;

pub const RTC_STATUS2_USER3: u32 = 1 << 5;

pub const RTC_STATUS2_INT2_EN: u32 = 1 << 6;

pub const RTC_STATUS2_TEST: u32 = 1 << 7;

crate::c_enum! {
    pub enum RtcRegister {
        Status1 = 0,
        Status2 = 1,
        DateTime = 2,
        Time = 3,
        FreqDuty = 4,
        Alarm2Time = 5,
        ClockAdj = 6,
        User = 7,
        UpCounter = 8,
        FoutHi = 9,
        FoutLo = 0xa,
        Alarm1Date = 0xc,
        Alarm2Date = 0xd,
    }
}
#[allow(non_upper_case_globals)]
impl RtcRegister {
    pub const Alarm1Time: Self = Self::FreqDuty;
}

crate::c_enum! {
    pub enum RtcInt1Mode {
        Disabled = 0,
        FreqDuty = 1,
        MinEdge = 2,
        MinSteady = 3,
        Alarm1 = 4,
        MinSteadyPulse = 7,
        R32kHz = 8,
    }
}
