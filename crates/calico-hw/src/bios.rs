// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! BIOS calls.
//!
//! The calls whose name ends in TWL upstream only exist in DSi mode, and panic otherwise.

use core::{arch::asm, ffi::c_void};

#[cfg(not(calico_gba))]
mod ds;
#[cfg(calico_gba)]
mod gba;

#[cfg(not(calico_gba))]
pub use ds::*;
#[cfg(calico_gba)]
pub use gba::*;

/// # Safety
///
/// The arguments have to fit the call.
#[instruction_set(arm::a32)]
unsafe fn svc<const N: u32>(r0: u32, r1: u32, r2: u32, r3: u32) -> (u32, u32) {
    let (out0, out1);
    // SAFETY: the BIOS preserves the registers that a function call preserves.
    unsafe {
        asm!("swi {n} << 16", n = const N, inlateout("r0") r0 => out0, inlateout("r1") r1 => out1,
            in("r2") r2, in("r3") r3, clobber_abi("C"));
    }
    (out0, out1)
}

fn addr<T>(ptr: *const T) -> u32 {
    ptr as usize as u32
}

/// Copies or fills memory. `mode` is made from `svc_set_size_16` or `svc_set_size_32` and the
/// `SVC_SET_*` flags of [`calico_abi::bios`].
///
/// # Safety
///
/// Both pointers have to be aligned to the unit and valid for the size in `mode`. With
/// `SVC_SET_FIXED`, only one unit is read.
#[doc(alias = "svcCpuSet")]
pub unsafe fn cpu_set(src: *const c_void, dst: *mut c_void, mode: u32) {
    // SAFETY: the caller upholds the requirements.
    unsafe { svc::<0x0b>(addr(src), addr(dst), mode, 0) };
}

#[doc(alias = "SvcBitUnpackParams")]
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct BitUnpackParams {
    pub in_length_bytes: u16,
    pub in_width_bits: u8,
    pub out_width_bits: u8,
    /// Value that is added to each unit. Bit 31 adds it to units of 0 as well.
    pub data_offset: u32,
}
const _: () = assert!(size_of::<BitUnpackParams>() == 8);

macro_rules! unpackers {
    ($($(#[$meta:meta])* $name:ident = $n:literal;)*) => {
        $(
            $(#[$meta])*
            ///
            /// # Safety
            ///
            /// `src` has to be aligned to 4 bytes and point to complete data with a valid header.
            /// `dst` has to be aligned to 2 bytes and valid for the size in that header.
            pub unsafe fn $name(src: *const c_void, dst: *mut c_void) {
                // SAFETY: the caller upholds the requirements.
                unsafe { svc::<$n>(addr(src), addr(dst), 0, 0) };
            }
        )*
    };
}

#[cfg(calico_gba)]
use unpackers;

unpackers! {
    /// Decompresses LZ77 data with byte writes, which VRAM does not support.
    #[doc(alias = "svcLZ77UncompWram")]
    lz77_uncomp_wram = 0x11;
    /// Decompresses run-length data with byte writes, which VRAM does not support.
    #[doc(alias = "svcRLUncompWram")]
    rl_uncomp_wram = 0x14;
}

#[cfg(any(target_feature = "v5te", calico_gba))]
unpackers! {
    /// Undoes an 8-bit difference filter with byte writes, which VRAM does not support.
    #[doc(alias = "svcDiff8bitUnfilterWram")]
    diff8_unfilter_wram = 0x16;
    /// Undoes a 16-bit difference filter.
    #[doc(alias = "svcDiff16bitUnfilter")]
    diff16_unfilter = 0x18;
}

/// Widens units of 1 to 8 bits to units of 1 to 32 bits.
///
/// # Safety
///
/// `src` has to be valid for the length in `params`, and `dst` has to be aligned to 4 bytes and
/// valid for the length of the result.
#[doc(alias = "svcBitUnpack")]
pub unsafe fn bit_unpack(src: *const c_void, dst: *mut c_void, params: &BitUnpackParams) {
    // SAFETY: the caller upholds the requirements.
    unsafe { svc::<0x10>(addr(src), addr(dst), addr(params), 0) };
}
