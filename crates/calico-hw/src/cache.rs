// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Cache maintenance of the ARM9.
//!
//! The ARM7, DMA and other devices do not see the data cache. Flush a buffer before they read it
//! and before they write it. All operations cover whole cache lines of 32 bytes, so buffers that
//! something else writes to should be aligned to that.

use calico_abi::cp15::*;
use core::arch::asm;

macro_rules! cache_op {
    ($reg:literal, $value:expr) => {
        // SAFETY: none of the operations used here changes what the program observes, except for
        // `dcache_invalidate`, which is unsafe itself.
        unsafe { asm!(concat!("mcr p15, 0, {}, ", $reg), in(reg) $value, options(nostack, preserves_flags)) }
    };
}

fn lines(addr: *const u8, size: usize) -> impl Iterator<Item = usize> {
    let addr = addr as usize;
    (addr & !(ARM_CACHE_LINE_SZ as usize - 1)..addr + size).step_by(ARM_CACHE_LINE_SZ as usize)
}

/// Waits until buffered writes have reached memory. The flush functions already do this.
#[doc(alias = "armDrainWriteBuffer")]
#[instruction_set(arm::a32)]
pub fn drain_write_buffer() {
    cache_op!("c7, c10, 4", 0);
}

#[doc(alias = "armDCacheFlushAll")]
#[instruction_set(arm::a32)]
pub fn dcache_flush_all() {
    for way in 0..ARM_DCACHE_WAYS {
        for line in (0..ARM_DCACHE_SZ / ARM_DCACHE_WAYS).step_by(ARM_CACHE_LINE_SZ as usize) {
            cache_op!("c7, c14, 2", way << (32 - ARM_DCACHE_WAYS_LOG2) | line);
        }
    }
    drain_write_buffer();
}

/// Writes back and drops the cache lines of a memory range. Works with any address.
///
/// [`dcache_flush_all`] is faster for ranges of 16 KB and more.
#[doc(alias = "armDCacheFlush")]
#[instruction_set(arm::a32)]
pub fn dcache_flush<T: ?Sized>(range: *const T, size: usize) {
    for line in lines(range.cast(), size) {
        cache_op!("c7, c14, 1", line);
    }
    drain_write_buffer();
}

/// Drops the cache lines of a memory range without writing them back.
///
/// # Safety
///
/// Writes to the touched cache lines that are not in memory yet are lost, including writes to
/// neighboring objects.
#[doc(alias = "armDCacheInvalidate")]
#[instruction_set(arm::a32)]
pub unsafe fn dcache_invalidate(range: *const u8, size: usize) {
    for line in lines(range, size) {
        cache_op!("c7, c6, 1", line);
    }
}

#[doc(alias = "armICacheInvalidateAll")]
#[instruction_set(arm::a32)]
pub fn icache_invalidate_all() {
    cache_op!("c7, c5, 0", 0);
}

/// Drops the instruction cache lines of a memory range, after new code was flushed to it.
#[doc(alias = "armICacheInvalidate")]
#[instruction_set(arm::a32)]
pub fn icache_invalidate(range: *const u8, size: usize) {
    for line in lines(range, size) {
        cache_op!("c7, c5, 1", line);
    }
}
