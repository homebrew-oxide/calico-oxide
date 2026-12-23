// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! System library for the Nintendo DS and DSi.
//!
//! Build a program for `armv5te-none-eabi` to run it on the ARM9 and for `thumbv4t-none-eabi` to
//! run it on the ARM7, and link it with `-Tds9.ld` or `-Tds7.ld`. Both processors need a program:
//! they wait for each other during startup, and the ARM7 serves most devices for the ARM9.
//!
//! With `--cfg calico_gba` in the compiler flags, the crate supports the Game Boy Advance instead:
//! threads, interrupts, ticks, timers, DMA, the keypad and the LCD. Link such programs with
//! `-Tgba-cart.ld` or `-Tgba-mb.ld`.
//!
//! The crate is empty on other targets. The parts that do not depend on the hardware live in
//! [`calico_abi`] and [`calico_sched`] and work everywhere.

#![no_std]
#![cfg(target_arch = "arm")]
#![deny(unsafe_code)]

pub use calico_abi as abi;
pub use calico_dev as dev;
pub use calico_hw as hw;

/// Memory map.
pub mod mm {
    #[cfg(calico_gba)]
    pub use calico_abi::gba::mm::*;
    #[cfg(not(any(target_feature = "v5te", calico_gba)))]
    pub use calico_abi::mm::arm7::*;
    #[cfg(target_feature = "v5te")]
    pub use calico_abi::mm::arm9::*;
    #[cfg(not(calico_gba))]
    pub use calico_abi::mm::*;
}
pub use calico_hw::{bios, cell::IrqCell, cpu, dma, irq, regs};
#[cfg(target_feature = "v5te")]
pub use calico_hw::{cache, cp15};
#[cfg(not(calico_gba))]
pub use calico_hw::{mem::CacheAligned, ndma};

#[cfg(not(calico_gba))]
#[macro_use]
mod dsi_only;

#[cfg(not(calico_gba))]
pub mod blk;
#[cfg(not(calico_gba))]
pub mod debug;
#[cfg(not(calico_gba))]
pub mod env;
#[cfg(not(calico_gba))]
pub mod gbacart;
pub mod keypad;
pub mod lcd;
#[cfg(not(calico_gba))]
pub mod mic;
#[cfg(not(calico_gba))]
pub mod netbuf;
#[cfg(not(calico_gba))]
pub mod ntrcard;
#[cfg(not(calico_gba))]
pub mod pm;
#[cfg(not(calico_gba))]
pub mod pxi;
#[cfg(not(calico_gba))]
pub mod scfg;
#[cfg(not(calico_gba))]
pub mod smutex;
#[cfg(not(calico_gba))]
pub mod sound;
pub mod start;
pub mod sync;
#[cfg(not(calico_gba))]
pub mod system;
pub mod thread;
pub mod tick;
pub mod timer;
#[cfg(not(calico_gba))]
pub mod tlnc;
#[cfg(not(calico_gba))]
pub mod touch;
#[cfg(not(calico_gba))]
pub mod wlmgr;

#[cfg(target_feature = "v5te")]
pub mod nitrorom;
#[cfg(target_feature = "v5te")]
pub mod ovl;

#[cfg(not(any(target_feature = "v5te", calico_gba)))]
pub mod aes;
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
pub mod codec;
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
pub mod gpio;
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
pub mod i2c;
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
pub mod mcu;
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
pub mod mwl;
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
pub mod ntrwifi;
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
pub mod nvram;
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
pub mod pmic;
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
pub mod rtc;
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
pub mod spi;
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
pub mod tmio;
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
pub mod tsc;
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
pub mod twlblk;
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
pub mod twlwifi;
