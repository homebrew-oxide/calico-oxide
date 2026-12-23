// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Threads.
//!
//! The runnable thread with the highest priority (the lowest number) always runs. Threads of equal
//! priority do not share time on their own, they have to call [`yield_now`].

use crate::tick::{self, TickTask, TooManyTasks};
use calico_hw::kernel;
use core::{marker::PhantomData, mem::MaybeUninit};

pub use calico_hw::kernel::{SpawnError, Stack, local_storage_size};
pub use calico_sched::{MAIN_PRIO, MAX_PRIO, MAX_THREADS, MIN_PRIO, Match, Status, ThreadId};

/// Refers to a thread. The handle of a thread that was joined may refer to a newer thread.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Thread(pub(crate) ThreadId);

impl Thread {
    pub fn id(self) -> ThreadId {
        self.0
    }

    #[doc(alias = "threadIsValid")]
    pub fn is_valid(self) -> bool {
        self.status() != Status::Uninitialized
    }

    pub fn status(self) -> Status {
        kernel::status(self.0)
    }

    /// Current priority, including what the thread inherits from threads that wait for it.
    pub fn prio(self) -> u8 {
        kernel::prio(self.0)
    }

    pub fn base_prio(self) -> u8 {
        kernel::base_prio(self.0)
    }

    /// Undoes one [`Self::pause`], or starts a thread made by [`create`].
    #[doc(alias = "threadStart")]
    pub fn start(self) {
        kernel::start(self.0);
    }

    /// Keeps the thread from running until [`Self::start`] is called as often as this.
    #[doc(alias = "threadPause")]
    pub fn pause(self) {
        kernel::pause(self.0);
    }

    #[doc(alias = "threadSetPrio")]
    pub fn set_prio(self, prio: u8) {
        kernel::set_prio(self.0, prio);
    }
}

/// Owns a thread. Dropping it lets the thread continue on its own.
#[must_use = "dropping the handle detaches the thread"]
#[derive(Debug)]
pub struct JoinHandle(ThreadId);

impl JoinHandle {
    pub fn thread(&self) -> Thread {
        Thread(self.0)
    }

    /// Waits until the thread ends and returns its result. Its stack can be used again afterwards.
    #[doc(alias = "threadJoin")]
    pub fn join(self) -> i32 {
        let id = self.0;
        core::mem::forget(self);
        kernel::join(id)
    }

    pub fn is_finished(&self) -> bool {
        self.thread().status() == Status::Finished
    }
}

impl Drop for JoinHandle {
    fn drop(&mut self) {
        kernel::detach(self.0);
    }
}

/// Creates a thread that does not run before [`Thread::start`].
///
/// Every thread has its own copy of `#[thread_local]` data, which takes [`local_storage_size`]
/// bytes of the stack.
#[doc(alias("threadPrepare", "threadAttachLocalStorage"))]
pub fn create<F, const SIZE: usize>(
    stack: &'static Stack<SIZE>,
    prio: u8,
    entry: F,
) -> Result<JoinHandle, SpawnError>
where
    F: FnOnce() -> i32 + Send + 'static,
{
    kernel::spawn(stack, prio, entry).map(JoinHandle)
}

/// Like [`create`], with a stack whose size is not known in advance.
///
/// Nothing uses `memory` any more after [`JoinHandle::join`] returned, or if this fails. A caller
/// that got it by leaking a box can free it then.
pub fn create_in<F>(
    memory: &'static mut [MaybeUninit<u64>],
    prio: u8,
    entry: F,
) -> Result<JoinHandle, SpawnError>
where
    F: FnOnce() -> i32 + Send + 'static,
{
    kernel::spawn_in(memory, prio, entry).map(JoinHandle)
}

/// Creates a thread and starts it.
///
/// ```ignore
/// static STACK: Stack<2048> = Stack::new();
/// let worker = thread::spawn(&STACK, MAIN_PRIO + 1, || 42)?;
/// assert_eq!(worker.join(), 42);
/// ```
pub fn spawn<F, const SIZE: usize>(
    stack: &'static Stack<SIZE>,
    prio: u8,
    entry: F,
) -> Result<JoinHandle, SpawnError>
where
    F: FnOnce() -> i32 + Send + 'static,
{
    let handle = create(stack, prio, entry)?;
    handle.thread().start();
    Ok(handle)
}

#[doc(alias = "threadGetSelf")]
pub fn current() -> Thread {
    Thread(kernel::current())
}

/// Lets other threads of the same priority run.
#[doc(alias = "threadYield")]
pub fn yield_now() {
    kernel::yield_now();
}

/// Ends the current thread without running destructors.
#[doc(alias = "threadExit")]
pub fn exit(code: i32) -> ! {
    kernel::exit(code)
}

/// Waits for one of the interrupts in `mask` and returns which ones happened.
///
/// With `next` unset, this returns at once if one happened since the last wait.
#[doc(alias = "threadIrqWait")]
pub fn wait_irq(next: bool, mask: u32) -> u32 {
    kernel::wait_irq(0, next, mask)
}

/// Like [`wait_irq`], for the second interrupt controller.
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
#[doc(alias = "threadIrqWait2")]
pub fn wait_irq2(next: bool, mask: u32) -> u32 {
    kernel::wait_irq(1, next, mask)
}

/// Waits for the start of the next vertical blanking period.
#[doc(alias = "threadWaitForVBlank")]
pub fn wait_vblank() {
    wait_irq(true, calico_abi::irq::IRQ_VBLANK);
}

/// Sleeps for a number of system ticks, see [`tick::TICK_FREQ`].
#[doc(alias = "threadSleepTicks")]
pub fn sleep_ticks(ticks: u32) {
    tick::sleep(ticks);
}

#[doc(alias = "threadSleep")]
pub fn sleep_us(us: u32) {
    sleep_ticks(tick::ticks_from_usec(us));
}

/// Wakes a thread at a fixed rate.
pub struct Timer {
    task: TickTask,
}

impl Timer {
    #[doc(alias = "threadTimerStartTicks")]
    pub fn start_ticks(period: u32) -> Result<Self, TooManyTasks> {
        Ok(Self { task: TickTask::start_waking(period)? })
    }

    #[doc(alias = "threadTimerStart")]
    pub fn start_hz(rate: u32) -> Result<Self, TooManyTasks> {
        Self::start_ticks(tick::ticks_from_hz(rate))
    }

    /// Waits for the next tick of the timer. Ticks that pass while nobody waits are lost.
    #[doc(alias = "threadTimerWait")]
    pub fn wait(&self) {
        self.task.wait();
    }
}

/// Queue of blocked threads, to build other primitives on.
#[doc(alias = "ThrListNode")]
pub struct WaitQueue {
    // Gives each queue its own address.
    _id: u8,
    _pinned: PhantomData<core::cell::Cell<()>>,
}

// SAFETY: there is no data, and the kernel serializes all operations.
#[allow(unsafe_code)]
unsafe impl Sync for WaitQueue {}

impl WaitQueue {
    pub const fn new() -> Self {
        Self { _id: 0, _pinned: PhantomData }
    }

    pub(crate) fn key(&self) -> calico_sched::Queue {
        calico_sched::Queue::Key(&raw const *self as usize)
    }

    /// Blocks the current thread until it is woken with a condition that `token` meets.
    ///
    /// Returns 0 when the wait was cancelled, 1 when it was woken by value, and the matching bits
    /// when it was woken by mask.
    #[doc(alias = "threadBlock")]
    pub fn block(&self, token: u32) -> u32 {
        kernel::block(self.key(), token)
    }

    /// Wakes the thread with the highest priority that meets the condition.
    #[doc(alias("threadUnblockOneByValue", "threadUnblockOneByMask"))]
    pub fn unblock_one(&self, cond: Match) {
        kernel::unblock_one(self.key(), cond);
    }

    #[doc(alias("threadUnblockAllByValue", "threadUnblockAllByMask"))]
    pub fn unblock_all(&self, cond: Match) {
        kernel::unblock_all(self.key(), cond);
    }

    /// Wakes `thread` if it waits in this queue.
    #[doc(alias = "threadBlockCancel")]
    pub fn cancel(&self, thread: Thread) {
        kernel::cancel(self.key(), thread.0);
    }
}

impl Default for WaitQueue {
    fn default() -> Self {
        Self::new()
    }
}
