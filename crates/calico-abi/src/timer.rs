// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
#[allow(unused_imports)]
use crate::sysclock::*;

pub const TIMER_BASE_FREQ: u32 = SYSTEM_CLOCK;

pub const TIMER_PRESCALER_1: u32 = 0 << 0;

pub const TIMER_PRESCALER_64: u32 = 1 << 0;

pub const TIMER_PRESCALER_256: u32 = 2 << 0;

pub const TIMER_PRESCALER_1024: u32 = 3 << 0;

pub const TIMER_CASCADE: u32 = 1 << 2;

pub const TIMER_ENABLE_IRQ: u32 = 1 << 6;

pub const TIMER_ENABLE: u32 = 1 << 7;

/// Period of `freq` Hz in timer steps, rounded to the nearest step. `freq` must not be 0.
#[doc(alias = "timerCalcPeriod")]
pub const fn timer_calc_period(prescaler: u32, freq: u32) -> u32 {
    let base =
        if prescaler == 0 { TIMER_BASE_FREQ } else { TIMER_BASE_FREQ >> (prescaler * 2 + 4) };
    (base + freq / 2) / freq
}

/// Start value that makes a timer overflow with `freq` Hz, or 0 when the period is too long.
#[doc(alias = "timerCalcReload")]
pub const fn timer_calc_reload(prescaler: u32, freq: u32) -> u16 {
    let period = timer_calc_period(prescaler, freq);
    if period < 0x1_0000 { (0x1_0000 - period) as u16 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reload_values() {
        assert_eq!(timer_calc_period(TIMER_PRESCALER_1, 32768), 1023);
        assert_eq!(timer_calc_reload(TIMER_PRESCALER_1, 32768), 0xfc01);
        assert_eq!(timer_calc_period(TIMER_PRESCALER_64, 60), 8728);
        assert_eq!(timer_calc_reload(TIMER_PRESCALER_64, 60), 0xdde8);
        assert_eq!(timer_calc_reload(TIMER_PRESCALER_1, 60), 0);
    }
}
