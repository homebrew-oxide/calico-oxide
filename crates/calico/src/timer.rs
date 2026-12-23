// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Hardware timers.
//!
//! The [tick counter](crate::tick) uses timers 2 and 3.

use calico_abi::timer::*;
use calico_hw::regs::{timer_control, timer_count};

pub use calico_abi::timer::{
    TIMER_BASE_FREQ, TIMER_PRESCALER_1, TIMER_PRESCALER_64, TIMER_PRESCALER_256,
    TIMER_PRESCALER_1024, timer_calc_period, timer_calc_reload,
};

const fn irq_flag(irq: bool) -> u32 {
    if irq { TIMER_ENABLE_IRQ } else { 0 }
}

/// Starts a timer that overflows `freq` times per second.
#[doc(alias = "timerBegin")]
pub fn start(id: usize, prescaler: u32, freq: u32, irq: bool) {
    stop(id);
    timer_count(id).write(timer_calc_reload(prescaler, freq));
    timer_control(id).write((prescaler | TIMER_ENABLE | irq_flag(irq)) as u16);
}

/// Starts a timer that counts the overflows of the one before it.
#[doc(alias = "timerBeginCascade")]
pub fn start_cascade(id: usize, irq: bool) {
    stop(id);
    timer_count(id).write(0);
    timer_control(id).write((TIMER_CASCADE | TIMER_ENABLE | irq_flag(irq)) as u16);
}

#[doc(alias = "timerEnd")]
pub fn stop(id: usize) {
    timer_control(id).write(0);
}

#[doc(alias = "timerRead")]
pub fn read(id: usize) -> u16 {
    timer_count(id).read()
}
