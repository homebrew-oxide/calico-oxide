// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

use super::*;
use core::num::NonZeroI32;

pub use calico_abi::gba::bios::*;

/// Starts the program again.
#[doc(alias = "svcSoftReset")]
pub fn soft_reset() -> ! {
    // SAFETY: the call does not return.
    unsafe { svc::<0x00>(0, 0, 0, 0) };
    unreachable!()
}

/// Clears memory and registers, as `SVC_CLEAR_*` bits. The last 512 bytes of IWRAM stay.
///
/// # Safety
///
/// Nothing may use the memory that is cleared.
#[doc(alias = "svcRegisterRamReset")]
pub unsafe fn register_ram_reset(flags: u32) {
    // SAFETY: the caller upholds the requirements.
    unsafe { svc::<0x01>(flags, 0, 0, 0) };
}

/// Stops the processor until an interrupt is raised.
#[doc(alias = "svcHalt")]
pub fn halt() {
    // SAFETY: the call only pauses the processor.
    unsafe { svc::<0x02>(0, 0, 0, 0) };
}

/// Turns the processor and the LCD off until a keypad, cartridge or serial interrupt is raised.
#[doc(alias = "svcStop")]
pub fn stop() {
    // SAFETY: the call only pauses the console.
    unsafe { svc::<0x03>(0, 0, 0, 0) };
}

/// Stops the processor until one of the interrupts in `mask` was handled.
///
/// With `next` unset, interrupts since the last wait count as well. Other threads do not run
/// meanwhile, so prefer waiting for the interrupt with the scheduler.
#[doc(alias = "svcIntrWait")]
pub fn intr_wait(next: bool, mask: u32) {
    // SAFETY: the call only pauses the processor. Interrupt handlers run as usual.
    unsafe { svc::<0x04>(next.into(), mask, 0, 0) };
}

/// Like [`intr_wait`], for the next vertical blank.
#[doc(alias = "svcVBlankIntrWait")]
pub fn vblank_intr_wait() {
    // SAFETY: as for `intr_wait`.
    unsafe { svc::<0x05>(0, 0, 0, 0) };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DivResult {
    pub quot: i32,
    pub rem: i32,
}

#[doc(alias("svcDiv", "svcDivArm"))]
pub fn div_mod(num: i32, den: NonZeroI32) -> DivResult {
    // SAFETY: the call only uses registers.
    let (quot, rem) = unsafe { svc::<0x06>(num as u32, den.get() as u32, 0, 0) };
    DivResult { quot: quot as i32, rem: rem as i32 }
}

#[doc(alias = "svcSqrt")]
pub fn sqrt(value: u32) -> u16 {
    // SAFETY: the call only uses registers.
    unsafe { svc::<0x08>(value, 0, 0, 0).0 as u16 }
}

/// Angle of a tangent with 14 fractional bits. 0x10000 is a full turn.
#[doc(alias = "svcArcTan")]
pub fn arc_tan(tan: i16) -> i16 {
    // SAFETY: the call only uses registers.
    unsafe { svc::<0x09>(i32::from(tan) as u32, 0, 0, 0).0 as i16 }
}

/// Angle of a vector. 0x10000 is a full turn.
#[doc(alias = "svcArcTan2")]
pub fn arc_tan2(x: i32, y: i32) -> u16 {
    // SAFETY: the call only uses registers.
    unsafe { svc::<0x0a>(x as u32, y as u32, 0, 0).0 as u16 }
}

/// Like [`cpu_set`], but copies or fills blocks of 32 bytes and only supports 32-bit units.
///
/// # Safety
///
/// Both pointers have to be aligned to 4 bytes and valid for the size in `mode`, rounded up to 32
/// bytes. With `SVC_SET_FIXED`, only one word is read.
#[doc(alias = "svcCpuFastSet")]
pub unsafe fn cpu_fast_set(src: *const c_void, dst: *mut c_void, mode: u32) {
    // SAFETY: the caller upholds the requirements.
    unsafe { svc::<0x0c>(addr(src), addr(dst), mode, 0) };
}

/// Sum of all words of the BIOS.
#[doc(alias = "svcGetBiosChecksum")]
pub fn bios_checksum() -> u32 {
    // SAFETY: the call has no arguments.
    unsafe { svc::<0x0d>(0, 0, 0, 0).0 }
}

/// Calculates the registers of affine backgrounds. `out` must not be shorter than `params`.
#[doc(alias = "svcBgAffineSet")]
pub fn bg_affine_set(params: &[BgAffineParams], out: &mut [BgAffineData]) {
    assert!(out.len() >= params.len());
    let count = params.len() as u32;
    // SAFETY: both slices are valid for `count` entries.
    unsafe { svc::<0x0e>(addr(params.as_ptr()), addr(out.as_mut_ptr()), count, 0) };
}

/// Calculates the matrices of affine sprites. `stride` is the distance between the numbers of a
/// matrix in bytes: 2 for [`AffineData`], and 8 for the memory of the sprites.
///
/// # Safety
///
/// `out` has to be aligned to 2 bytes and valid for writes of four numbers per entry of `params`
/// at this distance.
#[doc(alias = "svcObjAffineSet")]
pub unsafe fn obj_affine_set(params: &[AffineParams], out: *mut i16, stride: u32) {
    // SAFETY: the slice is valid. The caller upholds the other requirements.
    unsafe { svc::<0x0f>(addr(params.as_ptr()), addr(out), params.len() as u32, stride) };
}

unpackers! {
    /// Decompresses LZ77 data with 16-bit writes.
    #[doc(alias = "svcLZ77UncompVram")]
    lz77_uncomp_vram = 0x12;
    /// Decompresses Huffman-coded data with 32-bit writes, so `dst` has to be aligned to 4 bytes.
    #[doc(alias = "svcHuffUncomp")]
    huff_uncomp = 0x13;
    /// Decompresses run-length data with 16-bit writes.
    #[doc(alias = "svcRLUncompVram")]
    rl_uncomp_vram = 0x15;
    /// Undoes an 8-bit difference filter with 16-bit writes.
    #[doc(alias = "svcDiff8bitUnfilterVram")]
    diff8_unfilter_vram = 0x17;
}

/// Moves the sound bias to 0x200 or to 0.
#[doc(alias = "svcSoundBias")]
pub fn sound_bias(enable: bool) {
    // SAFETY: the call only changes the bias register.
    unsafe { svc::<0x19>(enable.into(), 0, 0, 0) };
}

/// Sample rate that plays `wave` as the MIDI note `key`, plus `fine_tune` / 256 of a semitone.
///
/// # Safety
///
/// `wave` has to point to the header of a sample, whose second word is the rate of note 60.
#[doc(alias = "svcMidiKey2Freq")]
pub unsafe fn midi_key_to_freq(wave: *const c_void, key: u8, fine_tune: u8) -> u32 {
    // SAFETY: the caller upholds the requirements.
    unsafe { svc::<0x1f>(addr(wave), key.into(), fine_tune.into(), 0).0 }
}

/// Sends a program to other consoles, after the handshake. Returns 0 if that worked.
///
/// # Safety
///
/// `param` has to point to the parameters that the BIOS documents, and the program that they name
/// has to be valid.
#[doc(alias = "svcMultiBoot")]
pub unsafe fn multi_boot(param: *const c_void, mode: u32) -> u32 {
    // SAFETY: the caller upholds the requirements.
    unsafe { svc::<0x25>(addr(param), mode, 0, 0).0 }
}

/// Starts the console again, with the logo.
#[doc(alias = "svcHardReset")]
pub fn hard_reset() -> ! {
    // SAFETY: the call does not return.
    unsafe { svc::<0x26>(0, 0, 0, 0) };
    unreachable!()
}
