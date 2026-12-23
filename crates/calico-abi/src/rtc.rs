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

/// Command byte for a register access.
#[doc(alias = "RTC_CMD")]
pub const fn rtc_cmd(reg: RtcRegister, read: bool) -> u8 {
    (0x60 | (reg as u32 & 0xf) << 1 | read as u32) as u8
}

#[doc(alias = "rtcDecodeBcd")]
pub const fn rtc_decode_bcd(bcd: u8) -> u8 {
    (bcd >> 4).wrapping_mul(10).wrapping_add(bcd & 0xf)
}

/// Date and time in the order of the hardware register, decoded to binary.
#[doc(alias = "RtcDateTime")]
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct DateTime {
    /// Years since 2000.
    pub year: u8,
    /// 1 to 12.
    pub month: u8,
    /// 1 to 31.
    pub day: u8,
    /// Counts from Monday.
    pub weekday: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl DateTime {
    /// Decodes the seven bytes of [`RtcRegister::DateTime`].
    pub const fn from_register(raw: [u8; 7]) -> Self {
        Self {
            year: rtc_decode_bcd(raw[0]),
            month: rtc_decode_bcd(raw[1]),
            day: rtc_decode_bcd(raw[2]),
            weekday: rtc_decode_bcd(raw[3]),
            // Bit 6 is the afternoon flag, which is set even in 24-hour mode.
            hour: rtc_decode_bcd(raw[4] & 0x3f),
            minute: rtc_decode_bcd(raw[5]),
            second: rtc_decode_bcd(raw[6]),
        }
    }

    /// Seconds since 1970. Correct for the years 2000 to 2099.
    #[doc(alias = "rtcDateTimeToUnix")]
    pub fn to_unix(&self) -> u32 {
        const DAYS_BEFORE_MONTH: [u32; 12] =
            [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
        let year = 2000 + u32::from(self.year);
        // A dead battery can leave invalid digits, so the lookup must not fail.
        let month = usize::from(self.month.clamp(1, 12)) - 1;
        let leap_day = u32::from(year.is_multiple_of(4) && month > 1);
        let years = year - 1970;
        let days = u32::from(self.day.max(1)) - 1
            + DAYS_BEFORE_MONTH[month]
            + leap_day
            + 365 * years
            + (years + 1) / 4;
        let seconds =
            u32::from(self.second) + 60 * (u32::from(self.minute) + 60 * u32::from(self.hour));
        seconds.wrapping_add(days.wrapping_mul(86400))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_decode_to_unix_time() {
        let unix = |raw| DateTime::from_register(raw).to_unix();
        assert_eq!(unix([0x00, 0x01, 0x01, 5, 0x00, 0x00, 0x00]), 946_684_800);
        assert_eq!(unix([0x24, 0x02, 0x29, 3, 0x63, 0x59, 0x59]), 1_709_251_199);
        assert_eq!(unix([0x24, 0x03, 0x01, 4, 0x00, 0x00, 0x00]), 1_709_251_200);
        assert_eq!(unix([0x99, 0x12, 0x31, 3, 0x23, 0x59, 0x59]), 4_102_444_799);
        assert_eq!(DateTime::default().to_unix(), 946_684_800);
    }

    #[test]
    fn commands() {
        assert_eq!(rtc_cmd(RtcRegister::DateTime, true), 0x65);
        assert_eq!(rtc_cmd(RtcRegister::Status2, false), 0x62);
    }
}
