// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! BIOS calls.
//!
//! The calls whose name ends in TWL upstream only exist in DSi mode, and panic otherwise.

use crate::start::is_dsi_mode;
use calico_abi::bios::*;
use core::{arch::asm, ffi::c_void, marker::PhantomData, mem::MaybeUninit, num::NonZeroI32};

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

/// Runs an empty loop. An iteration takes 4 cycles from fast memory.
#[doc(alias = "svcWaitByLoop")]
pub fn wait_by_loop(iterations: i32) {
    // SAFETY: the call only uses registers.
    unsafe { svc::<0x03>(iterations as u32, 0, 0, 0) };
}

/// Stops the processor until an interrupt is raised.
#[doc(alias = "svcHalt")]
pub fn halt() {
    // SAFETY: the call only pauses the processor.
    unsafe { svc::<0x06>(0, 0, 0, 0) };
}

#[doc(alias = "SvcDivResult")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DivResult {
    pub quot: i32,
    pub rem: i32,
}

#[doc(alias("svcDivMod", "svcDivModImpl"))]
pub fn div_mod(num: i32, den: NonZeroI32) -> DivResult {
    // SAFETY: the call only uses registers.
    let (quot, rem) = unsafe { svc::<0x09>(num as u32, den.get() as u32, 0, 0) };
    DivResult { quot: quot as i32, rem: rem as i32 }
}

/// Copies or fills memory. `mode` is made from [`svc_set_size_16`] or [`svc_set_size_32`] and the
/// `SVC_SET_*` flags.
///
/// # Safety
///
/// Both pointers have to be aligned to the unit and valid for the size in `mode`. With
/// [`SVC_SET_FIXED`], only one unit is read.
#[doc(alias = "svcCpuSet")]
pub unsafe fn cpu_set(src: *const c_void, dst: *mut c_void, mode: u32) {
    // SAFETY: the caller upholds the requirements.
    unsafe { svc::<0x0b>(addr(src), addr(dst), mode, 0) };
}

#[doc(alias = "svcSqrt")]
pub fn sqrt(value: u32) -> u16 {
    // SAFETY: the call only uses registers.
    unsafe { svc::<0x0d>(value, 0, 0, 0).0 as u16 }
}

/// CRC-16 with the reflected polynomial 0xa001. Pass 0xffff to start.
#[doc(alias = "svcGetCRC16")]
pub fn crc16(initial: u16, data: &[u16]) -> u16 {
    let size = size_of_val(data) as u32;
    // SAFETY: the slice is valid and aligned.
    unsafe { svc::<0x0e>(initial.into(), addr(data.as_ptr()), size, 0).0 as u16 }
}

/// Whether this is a debug unit with 8 MB of main RAM.
pub fn is_debugger() -> bool {
    // SAFETY: the call has no arguments.
    unsafe { svc::<0x0f>(0, 0, 0, 0).0 != 0 }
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

unpackers! {
    /// Decompresses LZ77 data with byte writes, which VRAM does not support.
    #[doc(alias = "svcLZ77UncompWram")]
    lz77_uncomp_wram = 0x11;
    /// Decompresses run-length data with byte writes, which VRAM does not support.
    #[doc(alias = "svcRLUncompWram")]
    rl_uncomp_wram = 0x14;
}

#[cfg(target_feature = "v5te")]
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

/// Functions that feed the streaming decompressors.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct StreamCallbacks {
    /// Prepares reading and returns the header of the data, or a negative error.
    pub open: unsafe extern "C" fn(src: *const c_void, dst: *mut c_void, user: *mut c_void) -> i32,
    /// Ends reading. A negative result fails the call.
    pub close: Option<unsafe extern "C" fn(src: *const c_void) -> i32>,
    pub read_u8: unsafe extern "C" fn(src: *const c_void) -> u8,
    pub read_u16: Option<unsafe extern "C" fn(src: *const c_void) -> u16>,
    pub read_u32: unsafe extern "C" fn(src: *const c_void) -> u32,
}

/// Decompresses LZ77 data from a stream with 16-bit writes.
///
/// # Safety
///
/// The callbacks have to supply complete data for `src` and `user`, and `dst` has to be aligned to
/// 2 bytes and valid for the size in the header.
#[doc(alias = "svcLZ77UncompVramCallback")]
pub unsafe fn lz77_uncomp_vram_stream(
    src: *const c_void,
    dst: *mut c_void,
    user: *mut c_void,
    callbacks: &StreamCallbacks,
) -> i32 {
    let (src, dst, user, callbacks) = (addr(src), addr(dst), addr(user), addr(callbacks));
    // SAFETY: the caller upholds the requirements.
    let result = unsafe {
        if is_dsi_mode() {
            svc::<0x02>(src, dst, user, callbacks)
        } else {
            svc::<0x12>(src, dst, user, callbacks)
        }
    };
    result.0 as i32
}

/// Decompresses LZ77 data from a stream with byte writes. Only for DSi mode.
///
/// # Safety
///
/// As for [`lz77_uncomp_vram_stream`].
#[doc(alias = "svcLZ77UncompWramCallbackTWL")]
pub unsafe fn lz77_uncomp_wram_stream(
    src: *const c_void,
    dst: *mut c_void,
    user: *mut c_void,
    callbacks: &StreamCallbacks,
) -> i32 {
    assert_dsi();
    // SAFETY: the caller upholds the requirements.
    unsafe { svc::<0x01>(addr(src), addr(dst), addr(user), addr(callbacks)).0 as i32 }
}

/// Decompresses Huffman-coded data from a stream with 32-bit writes. `buffer` holds the tree.
///
/// # Safety
///
/// As for [`lz77_uncomp_vram_stream`], with `buffer` valid for 512 bytes.
#[doc(alias = "svcHuffUncompCallback")]
pub unsafe fn huff_uncomp_stream(
    src: *const c_void,
    dst: *mut c_void,
    buffer: *mut c_void,
    callbacks: &StreamCallbacks,
) -> i32 {
    // SAFETY: the caller upholds the requirements.
    unsafe { svc::<0x13>(addr(src), addr(dst), addr(buffer), addr(callbacks)).0 as i32 }
}

/// Decompresses run-length data from a stream with 16-bit writes.
///
/// # Safety
///
/// As for [`lz77_uncomp_vram_stream`].
#[doc(alias = "svcRLUncompVramCallback")]
pub unsafe fn rl_uncomp_vram_stream(
    src: *const c_void,
    dst: *mut c_void,
    user: *mut c_void,
    callbacks: &StreamCallbacks,
) -> i32 {
    // SAFETY: the caller upholds the requirements.
    unsafe { svc::<0x15>(addr(src), addr(dst), addr(user), addr(callbacks)).0 as i32 }
}

/// Writes the boot flag register of the ARM9.
#[cfg(target_feature = "v5te")]
#[doc(alias = "svcCustomPost")]
pub fn custom_post(flags: u32) {
    // SAFETY: the call only writes the register.
    unsafe { svc::<0x1f>(flags, 0, 0, 0) };
}

#[cfg(not(target_feature = "v5te"))]
pub use arm7::*;
#[cfg(not(target_feature = "v5te"))]
mod arm7 {
    use super::*;

    /// Stops the clocks until one of the enabled wake-up interrupts is raised.
    #[doc(alias = "svcSleep")]
    pub fn sleep() {
        // SAFETY: the call only pauses the processor.
        unsafe { svc::<0x07>(0, 0, 0, 0) };
    }

    /// Moves the sound bias to 0x200 or to 0, with `delay` loop iterations per step.
    #[doc(alias = "svcSoundBias")]
    pub fn sound_bias(enable: bool, delay: u32) {
        // SAFETY: the call only changes the bias register.
        unsafe { svc::<0x08>(enable.into(), delay, 0, 0) };
    }

    /// Entry of the sine table, for an index below 0x40.
    #[doc(alias = "svcGetSineTable")]
    pub fn sine_table(index: u32) -> u16 {
        assert!(index < 0x40);
        // SAFETY: the index is inside the table.
        unsafe { svc::<0x1a>(index, 0, 0, 0).0 as u16 }
    }

    /// Entry of the pitch table, for an index below 0x300.
    #[doc(alias = "svcGetPitchTable")]
    pub fn pitch_table(index: u32) -> u16 {
        assert!(index < 0x300);
        // The DSi BIOS looks at the wrong address.
        let index = if is_dsi_mode() { index.wrapping_sub(0x46a) } else { index };
        // SAFETY: the index is inside the table.
        unsafe { svc::<0x1b>(index, 0, 0, 0).0 as u16 }
    }

    /// Entry of the volume table, for an index below 0x2d4.
    #[doc(alias = "svcGetVolumeTable")]
    pub fn volume_table(index: u32) -> u8 {
        assert!(index < 0x2d4);
        // SAFETY: the index is inside the table.
        unsafe { svc::<0x1c>(index, 0, 0, 0).0 as u8 }
    }

    /// Writes the power-down register. Mode 0x40 switches to GBA mode.
    #[doc(alias = "svcCustomHalt")]
    pub fn custom_halt(mode: u32) -> ! {
        // SAFETY: the call only writes the register.
        unsafe { svc::<0x1f>(0, 0, mode, 0) };
        loop {
            core::hint::spin_loop();
        }
    }
}

fn assert_dsi() {
    assert!(is_dsi_mode(), "this BIOS call needs DSi mode");
}

/// Memory that the RSA calls work in.
#[doc(alias = "SvcRsaHeapContext")]
#[repr(C)]
pub struct RsaHeap<'a> {
    start: *mut c_void,
    end: *mut c_void,
    size: usize,
    _memory: PhantomData<&'a mut [u32]>,
}

#[doc(alias = "SvcRsaParams")]
#[repr(C)]
struct RsaParams {
    output: *mut c_void,
    input: *const c_void,
    key: *const c_void,
}

/// Block of [`SVC_RSA_BUFFER_SZ`] bytes: a signature or a modulus.
pub type RsaBlock = [u8; SVC_RSA_BUFFER_SZ as usize];

impl<'a> RsaHeap<'a> {
    #[doc(alias = "svcRsaHeapInitTWL")]
    pub fn new(memory: &'a mut [u32; SVC_RSA_HEAP_SZ as usize / 4]) -> Self {
        assert_dsi();
        let mut heap = MaybeUninit::<Self>::zeroed();
        // SAFETY: the memory is borrowed as long as the heap exists, and the all-zero start value
        // is a valid `Self`.
        unsafe {
            svc::<0x20>(addr(heap.as_mut_ptr()), addr(memory.as_mut_ptr()), SVC_RSA_HEAP_SZ, 0);
            heap.assume_init()
        }
    }

    /// Applies the public key `key` to `input`. Returns how many bytes of `output` are used.
    #[doc(alias = "svcRsaDecryptRawTWL")]
    pub fn decrypt_raw(
        &mut self,
        output: &mut RsaBlock,
        input: &RsaBlock,
        key: &RsaBlock,
    ) -> Option<usize> {
        let params = RsaParams {
            output: output.as_mut_ptr().cast(),
            input: input.as_ptr().cast(),
            key: key.as_ptr().cast(),
        };
        let mut size = 0usize;
        // SAFETY: all buffers have the size that the call expects.
        let ok = unsafe { svc::<0x21>(addr(self), addr(&params), addr(&raw mut size), 0).0 };
        (ok != 0).then_some(size)
    }

    /// Like [`Self::decrypt_raw`], but also removes the PKCS #1 padding.
    #[doc(alias = "svcRsaDecryptUnpadTWL")]
    #[must_use]
    pub fn decrypt_unpad(
        &mut self,
        output: &mut RsaBlock,
        input: &RsaBlock,
        key: &RsaBlock,
    ) -> bool {
        let (output, input) = (addr(output.as_mut_ptr()), addr(input.as_ptr()));
        // SAFETY: all buffers have the size that the call expects.
        unsafe { svc::<0x22>(addr(self), output, input, addr(key.as_ptr())).0 != 0 }
    }

    /// Like [`Self::decrypt_unpad`], for a SHA-1 digest in a DER structure.
    #[doc(alias = "svcRsaDecryptDerSha1TWL")]
    #[must_use]
    pub fn decrypt_der_sha1(
        &mut self,
        output: &mut Sha1Digest,
        input: &RsaBlock,
        key: &RsaBlock,
    ) -> bool {
        let (output, input) = (addr(output.as_mut_ptr()), addr(input.as_ptr()));
        // SAFETY: all buffers have the size that the call expects.
        unsafe { svc::<0x23>(addr(self), output, input, addr(key.as_ptr())).0 != 0 }
    }
}

pub type Sha1Digest = [u8; SVC_SHA1_DIGEST_SZ as usize];

/// Running SHA-1 computation.
#[doc(alias = "SvcSha1Context")]
#[repr(C)]
pub struct Sha1 {
    state: [u32; 5],
    total: [u32; 2],
    fragment: [u8; 64],
    fragment_size: u32,
    /// Filled in by the BIOS, which picks its own function when this is null.
    hash_block: u32,
}
const _: () = assert!(size_of::<Sha1>() == 100);

impl Sha1 {
    #[doc(alias = "svcSha1InitTWL")]
    #[expect(clippy::new_without_default, reason = "panics in DS mode")]
    pub fn new() -> Self {
        assert_dsi();
        let mut ctx = Self {
            state: [0; 5],
            total: [0; 2],
            fragment: [0; 64],
            fragment_size: 0,
            hash_block: 0,
        };
        // SAFETY: the structure has the layout that the call expects.
        unsafe { svc::<0x24>(addr(&raw mut ctx), 0, 0, 0) };
        ctx
    }

    #[doc(alias = "svcSha1UpdateTWL")]
    pub fn update(&mut self, data: &[u8]) {
        // SAFETY: the context is initialized and the slice is valid.
        unsafe { svc::<0x25>(addr(&raw mut *self), addr(data.as_ptr()), data.len() as u32, 0) };
    }

    #[doc(alias = "svcSha1DigestTWL")]
    pub fn finish(mut self) -> Sha1Digest {
        let mut digest = Sha1Digest::default();
        // SAFETY: the context is initialized and the digest has the right size.
        unsafe { svc::<0x26>(addr(digest.as_mut_ptr()), addr(&raw mut self), 0, 0) };
        digest
    }
}

#[doc(alias = "svcSha1CalcTWL")]
pub fn sha1(data: &[u8]) -> Sha1Digest {
    assert_dsi();
    let mut digest = Sha1Digest::default();
    // SAFETY: the slice is valid and the digest has the right size.
    unsafe {
        svc::<0x27>(addr(digest.as_mut_ptr()), addr(data.as_ptr()), data.len() as u32, 0);
    }
    digest
}

#[doc(alias = "svcSha1VerifyTWL")]
pub fn sha1_verify(a: &Sha1Digest, b: &Sha1Digest) -> bool {
    assert_dsi();
    // SAFETY: both digests have the right size.
    unsafe { svc::<0x28>(addr(a.as_ptr()), addr(b.as_ptr()), 0, 0).0 != 0 }
}

/// Fills `output` with pseudo-random bytes derived from `seed`.
#[doc(alias = "svcSha1RandomTWL")]
pub fn sha1_random(output: &mut [u8], seed: &[u8]) {
    assert_dsi();
    let (out, out_len) = (addr(output.as_mut_ptr()), output.len() as u32);
    // SAFETY: both slices are valid.
    unsafe { svc::<0x29>(out, out_len, addr(seed.as_ptr()), seed.len() as u32) };
}
