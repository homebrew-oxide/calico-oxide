// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Mutexes, condition variables and mailboxes.

#![allow(unsafe_code)]

use crate::thread::WaitQueue;
use calico_hw::{
    cell::IrqCell,
    cpu::IrqGuard,
    kernel::{self, RawMutex},
};
use calico_sched::{Match, Queue};
use core::{
    cell::{Cell, UnsafeCell},
    fmt,
    marker::PhantomData,
    ops::{Deref, DerefMut},
};

/// Mutex with priority inheritance: while threads wait for it, the owner runs with the highest
/// priority among them.
///
/// Interrupt handlers can only [`try_lock`](Self::try_lock) it. Share data with those in an
/// [`IrqCell`] instead.
pub struct Mutex<T: ?Sized> {
    raw: RawMutex,
    value: UnsafeCell<T>,
}

// SAFETY: the raw mutex lets only one thread at a time use the value.
unsafe impl<T: ?Sized + Send> Sync for Mutex<T> {}
// SAFETY: moving the mutex moves the value.
unsafe impl<T: ?Sized + Send> Send for Mutex<T> {}

impl<T> Mutex<T> {
    pub const fn new(value: T) -> Self {
        Self { raw: RawMutex::new(), value: UnsafeCell::new(value) }
    }

    pub fn into_inner(self) -> T {
        self.value.into_inner()
    }
}

impl<T: ?Sized> Mutex<T> {
    /// Waits until the mutex is free and takes it. A thread that already holds it blocks forever.
    #[doc(alias = "mutexLock")]
    pub fn lock(&self) -> MutexGuard<'_, T> {
        self.raw.lock();
        MutexGuard { mutex: self, _not_send: PhantomData }
    }

    #[doc(alias = "mutexTryLock")]
    pub fn try_lock(&self) -> Option<MutexGuard<'_, T>> {
        self.raw.try_lock().then_some(MutexGuard { mutex: self, _not_send: PhantomData })
    }

    #[doc(alias = "mutexIsLockedByCurrentThread")]
    pub fn is_locked_by_current_thread(&self) -> bool {
        self.raw.is_held_by_current()
    }

    pub fn get_mut(&mut self) -> &mut T {
        self.value.get_mut()
    }
}

impl<T: Default> Default for Mutex<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T: ?Sized> fmt::Debug for Mutex<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Mutex").finish_non_exhaustive()
    }
}

/// Unlocks the mutex when it is dropped.
#[must_use = "the mutex is unlocked when the guard is dropped"]
pub struct MutexGuard<'a, T: ?Sized> {
    mutex: &'a Mutex<T>,
    _not_send: PhantomData<*mut ()>,
}

// SAFETY: a shared guard only gives access to `&T`.
unsafe impl<T: ?Sized + Sync> Sync for MutexGuard<'_, T> {}

impl<T: ?Sized> Deref for MutexGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        // SAFETY: the current thread holds the mutex.
        unsafe { &*self.mutex.value.get() }
    }
}

impl<T: ?Sized> DerefMut for MutexGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: the current thread holds the mutex, and the guard is borrowed exclusively.
        unsafe { &mut *self.mutex.value.get() }
    }
}

impl<T: ?Sized> Drop for MutexGuard<'_, T> {
    #[doc(alias = "mutexUnlock")]
    fn drop(&mut self) {
        // Guards cannot leave their thread, so it is the owner.
        let _ = self.mutex.raw.unlock();
    }
}

/// Mutex that its owner can lock again. It only gives shared access to the value.
#[doc(alias = "RMutex")]
pub struct ReentrantMutex<T: ?Sized> {
    raw: RawMutex,
    count: Cell<u32>,
    value: T,
}

// SAFETY: only the thread that holds the raw mutex uses the counter and the value.
unsafe impl<T: ?Sized + Send> Sync for ReentrantMutex<T> {}

impl<T> ReentrantMutex<T> {
    pub const fn new(value: T) -> Self {
        Self { raw: RawMutex::new(), count: Cell::new(0), value }
    }
}

impl<T: ?Sized> ReentrantMutex<T> {
    #[doc(alias = "rmutexLock")]
    pub fn lock(&self) -> ReentrantGuard<'_, T> {
        if !self.raw.is_held_by_current() {
            self.raw.lock();
        }
        self.guard()
    }

    #[doc(alias = "rmutexTryLock")]
    pub fn try_lock(&self) -> Option<ReentrantGuard<'_, T>> {
        (self.raw.is_held_by_current() || self.raw.try_lock()).then(|| self.guard())
    }

    fn guard(&self) -> ReentrantGuard<'_, T> {
        let count = self.count.get().checked_add(1).expect("too many nested locks");
        self.count.set(count);
        ReentrantGuard { mutex: self, _not_send: PhantomData }
    }
}

/// Unlocks a [`ReentrantMutex`] when the last one is dropped.
#[must_use = "the mutex is unlocked when the guard is dropped"]
pub struct ReentrantGuard<'a, T: ?Sized> {
    mutex: &'a ReentrantMutex<T>,
    _not_send: PhantomData<*mut ()>,
}

impl<T: ?Sized> Deref for ReentrantGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.mutex.value
    }
}

impl<T: ?Sized> Drop for ReentrantGuard<'_, T> {
    #[doc(alias = "rmutexUnlock")]
    fn drop(&mut self) {
        let count = self.mutex.count.get() - 1;
        self.mutex.count.set(count);
        if count == 0 {
            // Guards cannot leave their thread, so it is the owner.
            let _ = self.mutex.raw.unlock();
        }
    }
}

/// Lets threads wait until another one changes data behind a mutex.
#[derive(Default)]
pub struct CondVar {
    // Gives each variable its own address.
    _id: u8,
}

/// All condition variables share a queue and use their address as the token.
static CONDVARS: WaitQueue = WaitQueue::new();

impl CondVar {
    pub const fn new() -> Self {
        Self { _id: 0 }
    }

    fn token(&self) -> u32 {
        &raw const *self as usize as u32
    }

    /// Releases the mutex, waits for a signal and takes the mutex again.
    #[doc(alias = "condvarWait")]
    pub fn wait<'a, T: ?Sized>(&self, guard: MutexGuard<'a, T>) -> MutexGuard<'a, T> {
        // Guards cannot leave their thread, so it is the owner.
        let _ = guard.mutex.raw.unlock_and_block(CONDVARS.key(), self.token());
        guard
    }

    /// Like [`Self::wait`], for a mutex that is locked any number of times.
    pub fn wait_reentrant<'a, T: ?Sized>(
        &self,
        guard: ReentrantGuard<'a, T>,
    ) -> ReentrantGuard<'a, T> {
        let mutex = guard.mutex;
        let count = mutex.count.replace(0);
        let _ = mutex.raw.unlock_and_block(CONDVARS.key(), self.token());
        mutex.count.set(count);
        guard
    }

    /// Wakes the waiting thread with the highest priority.
    #[doc(alias = "condvarSignal")]
    pub fn signal(&self) {
        CONDVARS.unblock_one(Match::Value(self.token()));
    }

    /// Wakes all waiting threads.
    #[doc(alias = "condvarBroadcast")]
    pub fn broadcast(&self) {
        CONDVARS.unblock_all(Match::Value(self.token()));
    }
}

struct Slots<W: ?Sized> {
    first: usize,
    len: usize,
    waiters: usize,
    words: W,
}

impl Slots<[u32]> {
    /// Position of the word that is `offset` words behind the first one.
    fn index(&self, offset: usize) -> usize {
        // A division is slow on these processors.
        let index = self.first + offset;
        if index >= self.words.len() { index - self.words.len() } else { index }
    }

    fn pop(&mut self) -> Option<u32> {
        if self.len == 0 {
            return None;
        }
        let word = self.words[self.first];
        self.first = self.index(1);
        self.len -= 1;
        Some(word)
    }
}

/// A mailbox of any size, so that all sizes share their code.
struct AnyMailbox<W: ?Sized>(IrqCell<Slots<W>>);

impl AnyMailbox<[u32]> {
    fn queue(&self) -> Queue {
        Queue::Key((&raw const *self).cast::<()>() as usize)
    }

    fn try_send(&self, message: u32) -> bool {
        let _guard = IrqGuard::new();
        let wake = self.0.with(|s| {
            if s.len == s.words.len() {
                return None;
            }
            let index = s.index(s.len);
            s.words[index] = message;
            s.len += 1;
            let wake = s.waiters != 0;
            s.waiters -= usize::from(wake);
            Some(wake)
        });
        if wake == Some(true) {
            kernel::unblock_one(self.queue(), Match::Value(0));
        }
        wake.is_some()
    }

    fn try_recv(&self) -> Option<u32> {
        self.0.with(Slots::pop)
    }

    fn recv(&self) -> u32 {
        let _guard = IrqGuard::new();
        loop {
            let message = self.0.with(|s| {
                let message = s.pop();
                s.waiters += usize::from(message.is_none());
                message
            });
            match message {
                Some(message) => return message,
                None => kernel::block(self.queue(), 0),
            };
        }
    }
}

/// Queue of up to `N` words between threads, or from an interrupt handler to a thread.
pub struct Mailbox<const N: usize>(AnyMailbox<[u32; N]>);

impl<const N: usize> Mailbox<N> {
    #[doc(alias = "mailboxPrepare")]
    pub const fn new() -> Self {
        assert!(N != 0);
        Self(AnyMailbox(IrqCell::new(Slots { first: 0, len: 0, waiters: 0, words: [0; N] })))
    }

    fn any(&self) -> &AnyMailbox<[u32]> {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.0.with(|s| s.len == 0)
    }

    /// Adds a message. Returns `false` when the mailbox is full.
    #[doc(alias = "mailboxTrySend")]
    pub fn try_send(&self, message: u32) -> bool {
        self.any().try_send(message)
    }

    #[doc(alias = "mailboxTryRecv")]
    pub fn try_recv(&self) -> Option<u32> {
        self.any().try_recv()
    }

    /// Takes the oldest message, or waits for one.
    #[doc(alias = "mailboxRecv")]
    pub fn recv(&self) -> u32 {
        self.any().recv()
    }
}

impl<const N: usize> Default for Mailbox<N> {
    fn default() -> Self {
        Self::new()
    }
}
