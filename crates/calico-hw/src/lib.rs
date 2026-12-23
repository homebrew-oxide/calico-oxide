// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! The only crate of calico that talks to the hardware directly.
//!
//! It is empty on hosts other than the two processors of the console. The ARM9 is recognized by
//! its ARMv5TE instruction set, everything else is built for the ARM7. `--cfg calico_gba` selects
//! the Game Boy Advance instead.

#![no_std]
#![cfg(target_arch = "arm")]
#![deny(unsafe_op_in_unsafe_fn)]

pub mod bios;
#[cfg(target_feature = "v5te")]
pub mod cache;
pub mod cell;
#[cfg(not(calico_gba))]
pub mod chainload;
#[cfg(target_feature = "v5te")]
pub mod cp15;
pub mod cpu;
#[cfg(target_feature = "v5te")]
pub mod dldi;
pub mod dma;
pub mod irq;
pub mod kernel;
#[cfg(not(calico_gba))]
pub mod mem;
#[cfg(not(calico_gba))]
pub mod ndma;
pub mod regs;
pub mod start;
