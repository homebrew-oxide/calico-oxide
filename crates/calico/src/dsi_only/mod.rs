// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! What programs only need in DSi mode.
//!
//! The linker script `ds7.ld` finds this code by the name of the module, and puts it into memory
//! that is not there in DS mode. Other code only gets here through `dsi_gates!`, and linking fails
//! if it takes another way. So types that other code formats or drops belong elsewhere.

/// Defines functions that run their body in DSi mode, from the memory of the DSi-only code. In DS
/// mode, they run the block after `else`.
macro_rules! dsi_gates {
    ($(
        $(#[$attr:meta])*
        $vis:vis fn $name:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)?
            $body:block else $fallback:block
    )*) => {$(
        $(#[$attr])*
        #[inline(never)]
        #[allow(unsafe_code)]
        // SAFETY: the linker scripts load the section like other code.
        #[unsafe(link_section = concat!(".dsi_gate.", stringify!($name)))]
        $vis fn $name($($arg: $ty),*) $(-> $ret)? {
            #[inline(never)]
            // SAFETY: the linker scripts load the section in DSi mode, which is checked below.
            #[unsafe(link_section = concat!(".twl.", stringify!($name)))]
            fn dsi_only($($arg: $ty),*) $(-> $ret)? $body

            if crate::system::is_dsi_mode() { dsi_only($($arg),*) } else $fallback
        }
    )*};
}

pub mod tlnc;

#[cfg(not(target_feature = "v5te"))]
pub mod codec;
#[cfg(not(target_feature = "v5te"))]
pub mod gpio;
#[cfg(not(target_feature = "v5te"))]
pub mod i2c;
#[cfg(not(target_feature = "v5te"))]
pub mod mcu;
#[cfg(not(target_feature = "v5te"))]
pub mod mic;
#[cfg(not(target_feature = "v5te"))]
pub mod scfg;
#[cfg(not(target_feature = "v5te"))]
pub mod tmio;
#[cfg(not(target_feature = "v5te"))]
pub mod twlblk;
#[cfg(not(target_feature = "v5te"))]
pub mod twlwifi;
