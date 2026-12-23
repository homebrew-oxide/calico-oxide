// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Block copies and fills of whole words, and access to shared main RAM.

use calico_abi::{env::*, mm_env::*};
use core::arch::global_asm;

global_asm!(
    ".section .itcm.calico_mem, \"ax\", %progbits",
    ".arm",
    ".balign 4",
    ".global __calico_copy32",
    ".type __calico_copy32, %function",
    "__calico_copy32:",
    "push {{r4-r10}}",
    "bics r12, r2, #0x1f",
    "beq 2f",
    "add r12, r0, r12",
    "1: ldm r1!, {{r3-r10}}",
    "stm r0!, {{r3-r10}}",
    "cmp r12, r0",
    "bne 1b",
    "2: tst r2, #0x10",
    "ldmne r1!, {{r4-r7}}",
    "stmne r0!, {{r4-r7}}",
    "tst r2, #0x08",
    "ldmne r1!, {{r4-r5}}",
    "stmne r0!, {{r4-r5}}",
    "tst r2, #0x04",
    "ldrne r4, [r1], #4",
    "strne r4, [r0], #4",
    "pop {{r4-r10}}",
    "bx lr",
    ".size __calico_copy32, . - __calico_copy32",
    ".global __calico_fill32",
    ".type __calico_fill32, %function",
    "__calico_fill32:",
    "push {{r4-r9}}",
    "bics r12, r2, #0x1f",
    "mov r4, r1",
    "mov r5, r1",
    "mov r6, r1",
    "mov r7, r1",
    "beq 2f",
    "add r12, r0, r12",
    "mov r3, r1",
    "mov r8, r1",
    "mov r9, r1",
    "1: stm r0!, {{r1, r3-r9}}",
    "cmp r12, r0",
    "bne 1b",
    "2: tst r2, #0x10",
    "stmne r0!, {{r4-r7}}",
    "tst r2, #0x08",
    "stmne r0!, {{r4-r5}}",
    "tst r2, #0x04",
    "strne r4, [r0], #4",
    "pop {{r4-r9}}",
    "bx lr",
    ".size __calico_fill32, . - __calico_fill32",
);

unsafe extern "C" {
    fn __calico_copy32(dst: *mut u32, src: *const u32, size: usize);
    fn __calico_fill32(dst: *mut u32, value: u32, size: usize);
}

/// Copies `src` to `dst`, which have to be equally long.
#[doc(alias = "armCopyMem32")]
pub fn copy32(dst: &mut [u32], src: &[u32]) {
    assert_eq!(dst.len(), src.len());
    // SAFETY: both slices are valid for their equal length and cannot overlap.
    unsafe { __calico_copy32(dst.as_mut_ptr(), src.as_ptr(), size_of_val(dst)) }
}

#[doc(alias = "armFillMem32")]
pub fn fill32(dst: &mut [u32], value: u32) {
    // SAFETY: the slice is valid for its length.
    unsafe { __calico_fill32(dst.as_mut_ptr(), value, size_of_val(dst)) }
}

/// Zeroes `size` bytes at `addr`.
///
/// # Safety
///
/// The range has to be writable, a multiple of 4 bytes, and must not contain Rust objects.
#[cfg(not(target_feature = "v5te"))]
pub(crate) unsafe fn clear_range(addr: u32, size: u32) {
    // SAFETY: the caller passes a valid range.
    unsafe { __calico_fill32(addr as usize as *mut u32, 0, size as usize) }
}

/// Addresses of the WRAM between the program and the system area at the end.
#[cfg(not(target_feature = "v5te"))]
pub fn free_wram() -> core::ops::Range<u32> {
    unsafe extern "C" {
        static __wram_bss_end: [u8; 0];
        static __sys_start: [u8; 0];
    }
    let addr = |symbol: *const [u8; 0]| symbol as usize as u32;
    addr(&raw const __wram_bss_end)..addr(&raw const __sys_start)
}

/// Gives a buffer cache lines of its own, which the other processor and DMA need.
///
/// Keep such buffers in statics or on the heap. The stack of the main thread of the ARM9 is in
/// DTCM, where nothing else reaches it.
#[derive(Clone, Copy, Default, Debug)]
#[repr(C, align(32))]
pub struct CacheAligned<T>(pub T);

/// Structure at a fixed address of shared main RAM.
///
/// Both processors use this memory, so every access is volatile and copies whole values.
#[derive(Clone, Copy)]
pub struct Shared<T>(*mut T);

impl<T: Copy> Shared<T> {
    /// # Safety
    ///
    /// `addr` has to be aligned for `T` and inside memory that is reserved for this purpose. Every
    /// bit pattern has to be a valid `T`.
    pub const unsafe fn at(addr: u32) -> Self {
        Self(addr as usize as *mut T)
    }

    /// # Safety
    ///
    /// As for [`Self::at`].
    pub const unsafe fn from_ptr(ptr: *mut T) -> Self {
        Self(ptr)
    }

    pub const fn as_ptr(self) -> *mut T {
        self.0
    }

    pub fn read(self) -> T {
        // SAFETY: `at` requires valid memory where every bit pattern is a `T`.
        unsafe { self.0.read_volatile() }
    }

    pub fn write(self, value: T) {
        // SAFETY: `at` requires valid memory that holds nothing else.
        unsafe { self.0.write_volatile(value) }
    }
}

impl<T: Copy> Shared<T> {
    /// Replaces the value with raw bytes, which have to be as many as `T` has.
    pub fn write_bytes(self, bytes: &[u8]) {
        assert_eq!(bytes.len(), size_of::<T>());
        for (i, byte) in bytes.iter().enumerate() {
            // SAFETY: the byte lies inside the value, and `at` requires that every bit pattern is
            // a `T`.
            unsafe { self.0.cast::<u8>().add(i).write_volatile(*byte) }
        }
    }
}

/// Names one field of a [`Shared`] structure as a [`Shared`] value of its own.
#[macro_export]
macro_rules! shared_field {
    ($shared:expr, $($field:tt)+) => {{
        let base = $crate::mem::Shared::as_ptr($shared);
        // SAFETY: the field lies inside the structure, so it has the same guarantees.
        #[allow(unsafe_code)]
        unsafe {
            $crate::mem::Shared::from_ptr(&raw mut (*base).$($field)+)
        }
    }};
}

macro_rules! shared {
    ($($(#[$meta:meta])* $name:ident: $ty:ty = $addr:expr;)*) => {
        $(
            $(#[$meta])*
            // SAFETY: the memory map reserves this address for the structure, which only has
            // integer fields.
            pub const $name: Shared<$ty> = unsafe { Shared::at($addr) };
        )*
    };
}

shared! {
    #[doc(alias = "g_envAppNdsHeader")]
    APP_NDS_HEADER: NdsHeader = MM_ENV_APP_NDS_HEADER;
    #[doc(alias = "g_envCardNdsHeader")]
    CARD_NDS_HEADER: NdsHeader = MM_ENV_CARD_NDS_HEADER;
    #[doc(alias = "g_envAppTwlHeader")]
    APP_TWL_HEADER: TwlHeader = MM_ENV_APP_TWL_HEADER;
    #[doc(alias = "g_envCardTwlHeader")]
    CARD_TWL_HEADER: TwlHeader = MM_ENV_CARD_TWL_HEADER;
    #[doc(alias = "g_envNdsArgvHeader")]
    ARGV_HEADER: NdsArgvHeader = MM_ENV_ARGV_HEADER;
    #[doc(alias = "g_envNdsBootstub")]
    BOOTSTUB: NdsBootstubHeader = MM_ENV_HB_BOOTSTUB;
    #[doc(alias = "g_envFwBootInfo")]
    FW_BOOT_INFO: FwBootInfo = MM_ENV_FW_BOOT_INFO;
    #[doc(alias = "g_envBootParam")]
    BOOT_PARAM: BootParam = MM_ENV_BOOT_PARAM;
    #[doc(alias = "g_envUserSettings")]
    USER_SETTINGS: UserSettings = MM_ENV_USER_SETTINGS;
    #[doc(alias = "g_envExtraInfo")]
    EXTRA_INFO: ExtraInfo = MM_ENV_FREE_FDA0;
    #[doc(alias = "g_envTwlSecureInfo")]
    TWL_SECURE_INFO: TwlSecureInfo = MM_ENV_TWL_HWINFO_S;
    #[doc(alias = "g_envTwlNormalInfo")]
    TWL_NORMAL_INFO: TwlNormalInfo = MM_ENV_TWL_HWINFO_N;
    #[doc(alias = "g_envTwlWlFirmInfo")]
    TWL_WL_FIRM_INFO: TwlWlFirmInfo = MM_ENV_TWL_WLFIRM_INFO;
    #[doc(alias = "g_envTwlDeviceList")]
    TWL_DEVICE_LIST: TwlDeviceList = MM_ENV_TWL_DEVICE_LIST;
    #[doc(alias = "g_envTwlResetFlags")]
    TWL_RESET_FLAGS: TwlResetFlags = MM_ENV_TWL_RESET_FLAGS;
    #[doc(alias = "g_scfgBackup")]
    SCFG_BACKUP: ScfgBackup = MM_ENV_TWL_SCFG_BACKUP;
    TRANSFER: TransferRegion = MM_ENV_FREE_FF60;
    DEBUG_BUFFER: DebugBuffer = MM_ENV_FREE_D000;
}
