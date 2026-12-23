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
