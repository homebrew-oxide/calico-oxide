// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! System library for the Nintendo DS and DSi.
//!
//! Build a program for `armv5te-none-eabi` to run it on the ARM9 and for `thumbv4t-none-eabi` to
//! run it on the ARM7, and link it with `-Tds9.ld` or `-Tds7.ld`. Both processors need a program:
//! they wait for each other during startup, and the ARM7 serves most devices for the ARM9.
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
    #[cfg(not(target_feature = "v5te"))]
    pub use calico_abi::mm::arm7::*;
    #[cfg(target_feature = "v5te")]
    pub use calico_abi::mm::arm9::*;
    pub use calico_abi::mm::*;
}
pub use calico_hw::{bios, cell::IrqCell, cpu, dma, irq, mem::CacheAligned, ndma, regs};
#[cfg(target_feature = "v5te")]
pub use calico_hw::{cache, cp15};

pub mod blk;
pub mod debug;
pub mod env;
pub mod gbacart;
pub mod keypad;
pub mod lcd;
pub mod mic;
pub mod netbuf;
pub mod ntrcard;
pub mod pm;
pub mod pxi;
pub mod scfg;
pub mod smutex;
pub mod sound;
pub mod start;
pub mod sync;
pub mod system;
pub mod thread;
pub mod tick;
pub mod timer;
pub mod tlnc;
pub mod touch;
pub mod wlmgr;

#[cfg(target_feature = "v5te")]
pub mod nitrorom;
#[cfg(target_feature = "v5te")]
pub mod ovl;

#[cfg(not(target_feature = "v5te"))]
pub mod aes;
#[cfg(not(target_feature = "v5te"))]
pub mod codec;
#[cfg(not(target_feature = "v5te"))]
pub mod gpio;
#[cfg(not(target_feature = "v5te"))]
pub mod i2c;
#[cfg(not(target_feature = "v5te"))]
pub mod mcu;
#[cfg(not(target_feature = "v5te"))]
pub mod mwl;
#[cfg(not(target_feature = "v5te"))]
pub mod ntrwifi;
#[cfg(not(target_feature = "v5te"))]
pub mod nvram;
#[cfg(not(target_feature = "v5te"))]
pub mod pmic;
#[cfg(not(target_feature = "v5te"))]
pub mod rtc;
#[cfg(not(target_feature = "v5te"))]
pub mod spi;
#[cfg(not(target_feature = "v5te"))]
pub mod tmio;
#[cfg(not(target_feature = "v5te"))]
pub mod tsc;
#[cfg(not(target_feature = "v5te"))]
pub mod twlblk;
#[cfg(not(target_feature = "v5te"))]
pub mod twlwifi;
