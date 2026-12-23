// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Block copies and fills of whole words, and access to shared main RAM.

use core::arch::global_asm;

#[cfg(not(calico_gba))]
mod ds;

#[cfg(not(calico_gba))]
pub use ds::*;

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
    unsafe { copy32_raw(dst.as_mut_ptr(), src.as_ptr(), dst.len()) }
}

/// Like [`copy32`], for memory that something else may write to at the same time.
///
/// # Safety
///
/// Both pointers have to be aligned and valid for `words` words, and the ranges must not overlap.
pub unsafe fn copy32_raw(dst: *mut u32, src: *const u32, words: usize) {
    // SAFETY: the caller upholds the requirements.
    unsafe { __calico_copy32(dst, src, words * size_of::<u32>()) }
}

#[doc(alias = "armFillMem32")]
pub fn fill32(dst: &mut [u32], value: u32) {
    // SAFETY: the slice is valid for its length.
    unsafe { __calico_fill32(dst.as_mut_ptr(), value, size_of_val(dst)) }
}
