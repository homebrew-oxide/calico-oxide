// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Mutex between the two processors.
//!
//! Unlike [`Mutex`](crate::sync::Mutex), it has no priority inheritance.

#![allow(unsafe_code)]

use crate::{
    pxi,
    thread::{self, WaitQueue},
};
use calico_hw::cpu::{IrqGuard, swap_word};
use calico_sched::Match;
use core::{cell::UnsafeCell, marker::PhantomData, mem::offset_of};

const CPU_SHIFT: u32 = 28;

/// Marks the locks of this processor.
#[doc(alias = "SMUTEX_MY_CPU_ID")]
pub const CPU_ID: u32 = if cfg!(target_feature = "v5te") { 9 } else { 7 };

/// Mutex in memory that both processors use. All zeros is an unlocked mutex.
#[repr(C)]
pub struct SMutex {
    /// Taken with a locked bus cycle by the processor that owns the mutex.
    spinner: UnsafeCell<u32>,
    /// The thread within that processor, and the processor in the top 4 bits.
    owner: UnsafeCell<u32>,
}
const _: () = assert!(size_of::<SMutex>() == 8 && offset_of!(SMutex, owner) == 4);

// SAFETY: a processor only changes the fields with interrupts masked, and the other one only after
// it took the spinner.
unsafe impl Sync for SMutex {}

/// Threads of this processor that wait for another thread of it.
static WAITERS: WaitQueue = WaitQueue::new();

/// Unlocks the mutex when it is dropped.
#[must_use = "the mutex is unlocked when the guard is dropped"]
pub struct SMutexGuard<'a> {
    mutex: &'a SMutex,
    _not_send: PhantomData<*mut ()>,
}

impl SMutex {
    /// The value of an unlocked mutex, to initialize shared memory with.
    ///
    /// A mutex in a static only works between threads of one processor.
    pub const fn new() -> Self {
        Self { spinner: UnsafeCell::new(0), owner: UnsafeCell::new(0) }
    }

    /// Uses a mutex in shared memory.
    ///
    /// # Safety
    ///
    /// `addr` has to be aligned to 4 bytes and name an initialized mutex that stays there, in main
    /// RAM that the ARM9 accesses without its data cache.
    pub const unsafe fn at(addr: u32) -> &'static Self {
        // SAFETY: the caller passes the address of a mutex.
        unsafe { &*(addr as usize as *const Self) }
    }

    fn owner(&self) -> u32 {
        // SAFETY: reads a valid field. The other processor may change it, so this is volatile.
        unsafe { self.owner.get().read_volatile() }
    }

    fn set_owner(&self, owner: u32) {
        // SAFETY: only called by the processor that holds the spinner.
        unsafe { self.owner.get().write_volatile(owner) }
    }

    /// Takes the mutex for this processor. Interrupts have to be masked.
    fn try_own(&self) -> bool {
        if self.owner() >> CPU_SHIFT == CPU_ID {
            return true;
        }
        // SAFETY: the field is valid and aligned.
        let free = unsafe { swap_word(1, self.spinner.get()) } == 0;
        if free {
            self.set_owner(CPU_ID << CPU_SHIFT);
        }
        free
    }

    fn try_take(&self) -> bool {
        let free = self.owner() == CPU_ID << CPU_SHIFT;
        if free {
            self.set_owner(CPU_ID << CPU_SHIFT | (thread::current().id().index() as u32 + 1));
        }
        free
    }

    fn token(&self) -> u32 {
        self.spinner.get() as usize as u32
    }

    #[doc(alias = "smutexLock")]
    pub fn lock(&self) -> SMutexGuard<'_> {
        let _guard = IrqGuard::new();
        loop {
            while !self.try_own() {
                pxi::wait_ping();
            }
            if self.try_take() {
                return SMutexGuard { mutex: self, _not_send: PhantomData };
            }
            WAITERS.block(self.token());
        }
    }

    #[doc(alias = "smutexTryLock")]
    pub fn try_lock(&self) -> Option<SMutexGuard<'_>> {
        let _guard = IrqGuard::new();
        let locked = self.try_own() && self.try_take();
        locked.then(|| SMutexGuard { mutex: self, _not_send: PhantomData })
    }
}

impl Default for SMutex {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for SMutexGuard<'_> {
    #[doc(alias = "smutexUnlock")]
    fn drop(&mut self) {
        let _guard = IrqGuard::new();
        // The spinner goes last, because the other processor may take the mutex right after it.
        self.mutex.set_owner(0);
        // SAFETY: this processor holds the spinner.
        unsafe { self.mutex.spinner.get().write_volatile(0) };
        pxi::ping();
        WAITERS.unblock_all(Match::Value(self.mutex.token()));
    }
}
