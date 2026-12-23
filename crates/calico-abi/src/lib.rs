// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Constants, layouts and encodings shared by the two processors of the Nintendo DS.
//!
//! Register constants keep their hardware names. Values that differ between the processors live
//! in the `arm7` and `arm9` submodules, so both sets can be used and tested on any host. The values
//! of the Game Boy Advance are in [`gba`].

#![no_std]
#![forbid(unsafe_code)]
// Hardware names are kept as they are, and zero-valued fields are spelled out like the others.
#![allow(non_upper_case_globals, clippy::identity_op, clippy::erasing_op)]

#[cfg(test)]
extern crate std;

/// Defines a field-less enum with checked conversion from its raw value.
#[doc(hidden)]
#[macro_export]
macro_rules! c_enum {
    ($(#[$meta:meta])* pub enum $name:ident { $($(#[$vmeta:meta])* $variant:ident = $value:expr,)* }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(u32)]
        pub enum $name { $($(#[$vmeta])* $variant = $value,)* }

        impl $name {
            pub const fn from_raw(raw: u32) -> Option<Self> {
                match raw {
                    $(raw if raw == Self::$variant as u32 => Some(Self::$variant),)*
                    _ => None,
                }
            }
        }
    };
}

/// One plus the index of the lowest set bit, or 0 for 0.
pub(crate) const fn ffs(x: u32) -> u32 {
    if x == 0 { 0 } else { x.trailing_zeros() + 1 }
}

pub mod aes;
pub mod bios;
pub mod blk;
pub mod codec;
pub mod cp15;
pub mod dma;
pub mod env;
mod env_consts;
pub mod gba;
pub mod gbacart;
pub mod gpio;
pub mod i2c;
pub mod io;
pub mod irq;
pub mod keypad;
pub mod lcd;
pub mod mcu;
pub mod mic;
pub mod mm;
pub mod mm_env;
pub mod ndma;
pub mod nitrorom;
pub mod ntrcard;
pub mod nvram;
pub mod packet;
pub mod pm;
pub mod pmic;
pub mod psr;
pub mod pxi;
pub mod rtc;
pub mod scfg;
pub mod sound;
pub mod spi;
pub mod sysclock;
pub mod system;
pub mod timer;
pub mod tlnc;
pub mod touch;
pub mod tsc;
pub mod vram;
pub mod wlmgr;
