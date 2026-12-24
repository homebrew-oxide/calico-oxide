// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Threads: context switches and memory around the decisions of [`calico_sched`].

use crate::{
    cell::IrqCell,
    cpu::{Context, IrqGuard, in_irq},
    irq,
};
use calico_abi::psr::*;
use calico_sched::{
    MAX_THREADS, Match, Mode, NotOwner, Queue, Scheduler, Status, ThreadId, check_irq_flags,
};
use core::{
    arch::global_asm,
    cell::{Cell, UnsafeCell},
    mem::MaybeUninit,
    ptr::NonNull,
};

/// Bytes at the top of each stack that BIOS calls use.
const BIOS_STACK: usize = 16;

struct Kernel {
    sched: Scheduler,
    /// Thread pointer of each thread, 8 bytes below its thread-local data.
    tls: [u32; MAX_THREADS],
    stacks: [Option<&'static IrqCell<bool>>; MAX_THREADS],
    detached: [bool; MAX_THREADS],
}

#[cfg_attr(target_feature = "v5te", unsafe(link_section = ".dtcm.calico_kernel"))]
static KERNEL: IrqCell<Kernel> = IrqCell::new(Kernel {
    sched: Scheduler::new(),
    tls: [0; MAX_THREADS],
    stacks: [None; MAX_THREADS],
    detached: [false; MAX_THREADS],
});

struct Contexts([UnsafeCell<Context>; MAX_THREADS]);

// SAFETY: a context is only written while its thread is being set up or suspended, and only read
// when it continues. Both happen with interrupts masked.
unsafe impl Sync for Contexts {}

static CONTEXTS: Contexts = Contexts([const { UnsafeCell::new(Context::ZERO) }; MAX_THREADS]);

/// Same memory layout as a word, so that the assembly below can load it.
#[repr(transparent)]
struct ThreadPointer(Cell<u32>);

// SAFETY: only written with interrupts masked, and read with a single instruction.
unsafe impl Sync for ThreadPointer {}

static THREAD_POINTER: ThreadPointer = ThreadPointer(Cell::new(0));

global_asm!(
    ".section .itcm.calico_context, \"ax\", %progbits",
    ".arm",
    ".balign 4",
    // Saves the registers that a function call preserves to r0, then loads the context at r1.
    ".global __calico_context_switch",
    ".type __calico_context_switch, %function",
    "__calico_context_switch:",
    "mrs r3, cpsr",
    "add r0, r0, #15 * 4",
    "adr r2, .Lresume",
    "msr cpsr_c, #{masked_svc}",
    "stmdb r0, {{r4-r14}}^",
    "nop",
    "stm r0, {{r2, r3, sp}}",
    "mov r0, r1",
    // r0 = context. Runs in supervisor mode.
    ".global __calico_context_load",
    ".type __calico_context_load, %function",
    "__calico_context_load:",
    "ldr lr, [r0, #15 * 4]",
    "ldr r3, [r0, #16 * 4]",
    "ldr sp, [r0, #17 * 4]",
    "msr spsr, r3",
    "ldm r0, {{r0-r14}}^",
    "nop",
    "movs pc, lr",
    ".Lresume:",
    "bx lr",
    ".global __calico_context_start",
    ".type __calico_context_start, %function",
    "__calico_context_start:",
    "msr cpsr_c, #{masked_svc}",
    "b __calico_context_load",
    // The compiler expects this function to preserve every register except r0.
    ".global __aeabi_read_tp",
    ".type __aeabi_read_tp, %function",
    "__aeabi_read_tp:",
    "ldr r0, ={thread_pointer}",
    "ldr r0, [r0]",
    "bx lr",
    ".type __calico_idle, %function",
    "__calico_idle:",
    ".if {arm9}",
    "mov r0, #0",
    "mcr p15, 0, r0, c7, c0, 4",
    ".else",
    "swi {halt} << 16",
    ".endif",
    "b __calico_idle",
    ".pool",
    masked_svc = const ARM_PSR_I | ARM_PSR_F | ARM_PSR_MODE_SVC,
    thread_pointer = sym THREAD_POINTER,
    arm9 = const cfg!(target_feature = "v5te") as u32,
    halt = const if cfg!(calico_gba) { 0x02 } else { 0x06 },
);

unsafe extern "C" {
    fn __calico_context_switch(save: *mut Context, load: *const Context);
    fn __calico_context_start(load: *const Context) -> !;
    fn __calico_idle();

    static __tls_image: [u8; 0];
    static __tls_image_sz: [u8; 0];
    static __tls_sz: [u8; 0];
    static mut __tls_main: [u8; 0];
}

const fn context(t: ThreadId) -> *mut Context {
    CONTEXTS.0[t.index()].get()
}

/// Size of the thread-local data that every thread gets, a multiple of 8.
#[doc(alias = "threadGetLocalStorageSize")]
pub fn local_storage_size() -> usize {
    (&raw const __tls_sz) as usize
}

/// Fills in the initial values of thread-local data and returns the thread pointer for it.
///
/// # Safety
///
/// `storage` has to be aligned to 8 bytes and valid for [`local_storage_size`] bytes.
unsafe fn init_local_storage(storage: *mut u8) -> u32 {
    let image = (&raw const __tls_image_sz) as usize;
    // SAFETY: the linker script puts `image` bytes at `__tls_image`, which is not more than the
    // whole size.
    unsafe {
        core::ptr::copy_nonoverlapping((&raw const __tls_image).cast(), storage, image);
        storage.add(image).write_bytes(0, local_storage_size() - image);
    }
    (storage as usize as u32).wrapping_sub(8)
}

/// Prepares the main and idle threads.
///
/// # Safety
///
/// Has to be called once, before anything uses threads.
pub(crate) unsafe fn init() {
    struct IdleStack(#[allow(dead_code)] UnsafeCell<[u64; 4]>);
    // SAFETY: only the BIOS call of the idle thread uses it.
    unsafe impl Sync for IdleStack {}
    static IDLE_STACK: IdleStack = IdleStack(UnsafeCell::new([0; 4]));

    let bottom = IDLE_STACK.0.get() as usize as u32;
    let mut idle = Context::ZERO;
    idle.r[13] = bottom + 8;
    idle.sp_svc = bottom + 32;
    idle.r[15] = __calico_idle as *const () as usize as u32;
    idle.psr = ARM_PSR_MODE_SYS;

    // SAFETY: no other thread runs yet, and the linker script reserves the data of the main
    // thread.
    let tp = unsafe {
        context(ThreadId::IDLE).write(idle);
        init_local_storage((&raw mut __tls_main).cast())
    };
    THREAD_POINTER.0.set(tp);
    KERNEL.with(|k| k.tls[..2].fill(tp));
}

fn mode() -> Mode {
    if in_irq() { Mode::Irq } else { Mode::Thread }
}

fn assert_can_block() {
    assert!(!in_irq(), "interrupt handlers cannot block");
}

/// Applies a decision of the scheduler and switches to the thread that it picked.
///
/// The guard keeps interrupts masked from the decision until the other thread runs. This thread
/// continues with interrupts masked, and the guard restores its own state.
fn reschedule<R>(guard: &IrqGuard, f: impl FnOnce(&mut Scheduler) -> (Option<ThreadId>, R)) -> R {
    let (next, result) = KERNEL.with(|k| f(&mut k.sched));
    if let Some(next) = next {
        switch_to(guard, next);
    }
    result
}

/// Part of [`reschedule`] that does not have to exist once per caller.
#[inline(never)]
fn switch_to(_guard: &IrqGuard, next: ThreadId) {
    let mode = mode();
    let switch = KERNEL.with(|k| {
        let from = k.sched.current();
        let to = k.sched.switch_to(next, mode)?;
        THREAD_POINTER.0.set(k.tls[to.index()]);
        (to != from).then_some((from, to))
    });
    if let Some((from, to)) = switch {
        // SAFETY: interrupts are masked, `from` is the running thread, and `to` is runnable, so
        // its context was filled in by `spawn`, `init` or an earlier switch.
        unsafe { __calico_context_switch(context(from), context(to)) };
    }
}

/// Wakes the threads that wait for an interrupt and applies the switch that the handler asked for.
///
/// # Safety
///
/// Interrupts have to be masked.
#[inline(always)]
pub(crate) unsafe fn finish_irq(bank: usize, bit: u32) -> u64 {
    // SAFETY: interrupts are masked, so no `with` is running and nothing else gets the value.
    let k = unsafe { &mut *KERNEL.as_ptr() };
    let hit = k.sched.irq_raised(bank, bit, irq_queue(bank));
    if hit != 0 {
        // SAFETY: the caller upholds the requirement.
        unsafe { irq::update_flags_masked(bank, |flags| flags & !hit) };
    }
    let from = k.sched.current();
    let Some(to) = k.sched.take_deferred().filter(|&to| to != from) else { return 0 };
    THREAD_POINTER.0.set(k.tls[to.index()]);
    context(to) as usize as u64 | (context(from) as usize as u64) << 32
}

/// Queue for the threads that wait for something named by its token.
const fn system_queue(which: usize) -> Queue {
    // Addresses of objects are never this small.
    Queue::Key(which)
}

const fn irq_queue(bank: usize) -> Queue {
    system_queue(1 + bank)
}

const JOIN: Queue = system_queue(3);

/// Memory for the stack of a thread.
///
/// Stacks have no overflow protection. Leave enough room for the deepest call chain and for the
/// thread-local data, which is stored at the top.
#[repr(C, align(8))]
pub struct Stack<const SIZE: usize> {
    memory: UnsafeCell<[MaybeUninit<u8>; SIZE]>,
    in_use: IrqCell<bool>,
}

// SAFETY: `in_use` makes sure that only one thread at a time uses the memory.
unsafe impl<const SIZE: usize> Sync for Stack<SIZE> {}

impl<const SIZE: usize> Stack<SIZE> {
    pub const fn new() -> Self {
        assert!(SIZE.is_multiple_of(8), "the size of a stack has to be a multiple of 8");
        Self {
            memory: UnsafeCell::new([const { MaybeUninit::uninit() }; SIZE]),
            in_use: IrqCell::new(false),
        }
    }
}

impl<const SIZE: usize> Default for Stack<SIZE> {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SpawnError {
    /// Another thread still uses the stack.
    StackInUse,
    /// The stack cannot hold the closure and the thread-local data.
    StackTooSmall,
    /// All [`MAX_THREADS`] slots are taken.
    TooManyThreads,
}

impl core::fmt::Display for SpawnError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::StackInUse => "another thread uses the stack",
            Self::StackTooSmall => "the stack is too small",
            Self::TooManyThreads => "too many threads",
        })
    }
}

impl core::error::Error for SpawnError {}

extern "C" fn thread_main<F: FnOnce() -> i32>(entry: NonNull<F>) -> ! {
    // SAFETY: `spawn` stored the closure there for this thread, which reads it once.
    let entry = unsafe { entry.read() };
    exit(entry())
}

/// Creates a paused thread that runs `entry`. [`start`] lets it run.
pub fn spawn<F, const SIZE: usize>(
    stack: &'static Stack<SIZE>,
    prio: u8,
    entry: F,
) -> Result<ThreadId, SpawnError>
where
    F: FnOnce() -> i32 + Send + 'static,
{
    if stack.in_use.with(|used| core::mem::replace(used, true)) {
        return Err(SpawnError::StackInUse);
    }
    let memory = stack.memory.get().cast();
    // SAFETY: this thread claimed the stack above.
    let result = unsafe { spawn_at(memory, SIZE, Some(&stack.in_use), prio, entry) };
    if result.is_err() {
        stack.in_use.with(|used| *used = false);
    }
    result
}

/// Like [`spawn`], with a stack whose size is not known in advance.
///
/// Nothing uses `memory` any more after [`join`] returned, or if this fails.
pub fn spawn_in<F>(
    memory: &'static mut [MaybeUninit<u64>],
    prio: u8,
    entry: F,
) -> Result<ThreadId, SpawnError>
where
    F: FnOnce() -> i32 + Send + 'static,
{
    let size = size_of_val(memory);
    // SAFETY: the caller gives the memory away.
    unsafe { spawn_at(memory.as_mut_ptr().cast(), size, None, prio, entry) }
}

/// # Safety
///
/// `memory` has to be aligned to 8 bytes and valid for `size` bytes, a multiple of 8. Nothing else
/// may use it until the thread is released.
unsafe fn spawn_at<F>(
    memory: *mut u8,
    size: usize,
    in_use: Option<&'static IrqCell<bool>>,
    prio: u8,
    entry: F,
) -> Result<ThreadId, SpawnError>
where
    F: FnOnce() -> i32 + Send + 'static,
{
    const { assert!(align_of::<F>() <= 8, "the closure needs more alignment than a stack has") };
    let main = thread_main::<F> as extern "C" fn(NonNull<F>) -> ! as usize as u32;
    // SAFETY: the caller upholds the requirements. The thread is paused, so it does not miss the
    // closure yet.
    unsafe {
        let (t, slot) = prepare(memory, size, in_use, prio, size_of::<F>(), main)?;
        slot.cast::<F>().write(entry);
        Ok(t)
    }
}

/// Part of [`spawn_at`] that does not depend on the closure. Returns where the closure belongs.
///
/// # Safety
///
/// As for [`spawn_at`]. `main` has to be the address of the [`thread_main`] for the closure.
#[cold]
#[inline(never)]
unsafe fn prepare(
    memory: *mut u8,
    size: usize,
    in_use: Option<&'static IrqCell<bool>>,
    prio: u8,
    entry_size: usize,
    main: u32,
) -> Result<(ThreadId, *mut u8), SpawnError> {
    let entry_size = entry_size.next_multiple_of(8);
    let used = BIOS_STACK + local_storage_size() + entry_size;
    if used + 64 > size {
        return Err(SpawnError::StackTooSmall);
    }

    let _guard = IrqGuard::new();
    let t = KERNEL.with(|k| k.sched.create(prio)).ok_or(SpawnError::TooManyThreads)?;

    // SAFETY: the memory belongs to the new thread. The offsets stay inside it because `used` is
    // smaller than its size, and they are multiples of 8, like the alignment of the memory.
    let (top, tp, slot) = unsafe {
        let top = memory.add(size);
        let storage = top.sub(BIOS_STACK + local_storage_size());
        (top as usize as u32, init_local_storage(storage), storage.sub(entry_size))
    };

    let mut ctx = Context::ZERO;
    ctx.r[0] = slot as usize as u32;
    ctx.r[13] = ctx.r[0];
    ctx.r[15] = main & !1;
    ctx.sp_svc = top;
    ctx.psr = ARM_PSR_MODE_SYS | if main & 1 != 0 { ARM_PSR_T } else { 0 };
    // SAFETY: the new thread has never run, and interrupts are masked.
    unsafe { context(t).write(ctx) };

    KERNEL.with(|k| {
        k.tls[t.index()] = tp;
        k.stacks[t.index()] = in_use;
        k.detached[t.index()] = false;
    });
    Ok((t, slot))
}

impl Kernel {
    /// Frees the slot and the stack of a finished thread.
    #[cold]
    fn release(&mut self, t: ThreadId) {
        if self.sched.release(t)
            && let Some(in_use) = self.stacks[t.index()].take()
        {
            in_use.with(|used| *used = false);
        }
    }
}

/// Ends the current thread.
#[cold]
pub fn exit(code: i32) -> ! {
    assert_can_block();
    core::mem::forget(IrqGuard::new());
    let next = KERNEL.with(|k| {
        let current = k.sched.current();
        let next = k.sched.exit(code, JOIN, current.index() as u32);
        if k.detached[current.index()] {
            k.release(current);
        }
        THREAD_POINTER.0.set(k.tls[next.index()]);
        next
    });
    // SAFETY: interrupts are masked until the next thread runs, so nothing reuses this stack
    // before. The context of `next` is valid as in `reschedule`.
    unsafe { __calico_context_start(context(next)) }
}

/// Waits until `t` ends, frees it and returns its exit code. Call this at most once per thread.
#[cold]
pub fn join(t: ThreadId) -> i32 {
    assert_can_block();
    let guard = IrqGuard::new();
    while KERNEL.with(|k| !matches!(k.sched.status(t), Status::Finished | Status::Uninitialized)) {
        block(JOIN, t.index() as u32);
    }
    let code = KERNEL.with(|k| {
        let code = k.sched.exit_code(t).unwrap_or(0);
        k.release(t);
        code
    });
    drop(guard);
    code
}

/// Frees `t` as soon as it ends, without a [`join`].
#[cold]
pub fn detach(t: ThreadId) {
    KERNEL.with(|k| {
        k.detached[t.index()] = true;
        k.release(t);
    });
}

pub fn current() -> ThreadId {
    KERNEL.with(|k| k.sched.current())
}

pub fn status(t: ThreadId) -> Status {
    KERNEL.with(|k| k.sched.status(t))
}

/// Priority of a thread, including what it inherits from threads that wait for its mutexes.
pub fn prio(t: ThreadId) -> u8 {
    KERNEL.with(|k| k.sched.prio(t))
}

pub fn base_prio(t: ThreadId) -> u8 {
    KERNEL.with(|k| k.sched.base_prio(t))
}

#[cold]
pub fn start(t: ThreadId) {
    reschedule(&IrqGuard::new(), |s| (s.start(t), ()));
}

pub fn pause(t: ThreadId) {
    reschedule(&IrqGuard::new(), |s| (s.pause(t), ()));
}

pub fn set_prio(t: ThreadId, prio: u8) {
    reschedule(&IrqGuard::new(), |s| (s.set_prio(t, prio), ()));
}

pub fn yield_now() {
    assert_can_block();
    reschedule(&IrqGuard::new(), |s| (s.yield_now(), ()));
}

/// Blocks the current thread until another one wakes `queue` with a matching token.
///
/// Returns 0 when the wait was cancelled, 1 when it was woken by value, and the matching bits when
/// it was woken by mask.
pub fn block(queue: Queue, token: u32) -> u32 {
    assert_can_block();
    let _guard = IrqGuard::new();
    let current = reschedule(&_guard, |s| (Some(s.block(queue, token)), s.current()));
    KERNEL.with(|k| k.sched.token(current))
}

pub fn unblock_one(queue: Queue, cond: Match) {
    reschedule(&IrqGuard::new(), |s| (s.unblock_one(queue, cond), ()));
}

pub fn unblock_all(queue: Queue, cond: Match) {
    reschedule(&IrqGuard::new(), |s| (s.unblock_all(queue, cond), ()));
}

pub fn cancel(queue: Queue, t: ThreadId) {
    reschedule(&IrqGuard::new(), |s| (s.cancel(queue, t), ()));
}

/// Waits until one of the interrupts in `mask` was handled and returns which.
///
/// With `next` unset, interrupts since the last wait count as well. `bank` is 1 for the second
/// controller of the ARM7.
pub fn wait_irq(bank: usize, next: bool, mask: u32) -> u32 {
    if mask == 0 {
        return 0;
    }
    assert_can_block();
    let _guard = IrqGuard::new();
    let mut ready = None;
    irq::update_flags(bank, |flags| {
        let check = check_irq_flags(flags, mask, next);
        ready = check.ready;
        check.flags
    });
    ready.unwrap_or_else(|| {
        KERNEL.with(|k| k.sched.expect_irqs(bank, mask));
        block(irq_queue(bank), mask)
    })
}

/// Mutex without data. Waiting threads lend their priority to the owner.
pub struct RawMutex {
    owner: IrqCell<Option<ThreadId>>,
}

impl RawMutex {
    pub const fn new() -> Self {
        Self { owner: IrqCell::new(None) }
    }

    fn token(&self) -> u32 {
        &raw const *self as usize as u32
    }

    /// Always `false` in interrupt mode, because handlers do not belong to a thread.
    pub fn is_held_by_current(&self) -> bool {
        !in_irq() && self.owner.with(|owner| *owner) == Some(current())
    }

    /// Interrupt handlers may use this too, if they unlock the mutex before they return.
    pub fn try_lock(&self) -> bool {
        let current = current();
        self.owner.with(|owner| {
            let free = owner.is_none();
            if free {
                *owner = Some(current);
            }
            free
        })
    }

    pub fn lock(&self) {
        assert_can_block();
        let guard = IrqGuard::new();
        reschedule(&guard, |s| (self.owner.with(|owner| s.lock(owner, self.token())), ()));
    }

    pub fn unlock(&self) -> Result<(), NotOwner> {
        if in_irq() {
            // The handler locked it, and no thread could start to wait since then.
            return self.owner.with(Option::take).map(drop).ok_or(NotOwner);
        }
        let guard = IrqGuard::new();
        reschedule(&guard, |s| match self.owner.with(|owner| s.unlock(owner, self.token())) {
            Ok(next) => (next, Ok(())),
            Err(e) => (None, Err(e)),
        })
    }

    /// Releases the mutex, blocks in `queue` and takes the mutex again.
    pub fn unlock_and_block(&self, queue: Queue, token: u32) -> Result<(), NotOwner> {
        assert_can_block();
        let guard = IrqGuard::new();
        reschedule(&guard, |s| {
            let next = self.owner.with(|owner| s.wait_condvar(owner, self.token(), queue, token));
            match next {
                Ok(next) => (Some(next), Ok(())),
                Err(e) => (None, Err(e)),
            }
        })?;
        self.lock();
        Ok(())
    }
}

impl Default for RawMutex {
    fn default() -> Self {
        Self::new()
    }
}
