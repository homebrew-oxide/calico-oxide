// SPDX-License-Identifier: ZPL-2.1
//! Threads, the primitives between them, and ticks.

use crate::check;
use calico::{
    IrqCell,
    abi::irq::{IRQ_TIMER0, IRQ_VBLANK},
    irq,
    mm::{MM_IWRAM, MM_IWRAM_SZ},
    sync::{CondVar, Mailbox, Mutex, ReentrantMutex},
    thread::{self, MAIN_PRIO, SpawnError, Stack, Status, WaitQueue},
    tick::{self, TickTask, ticks_from_hz, ticks_from_usec},
    timer,
};
use core::{cell::Cell, hint::black_box};

static STACKS: [Stack<1024>; 3] = [const { Stack::new() }; 3];
static SMALL_STACK: Stack<64> = Stack::new();

/// Names of the steps in the order in which they happened.
static ORDER: IrqCell<([u8; 16], usize)> = IrqCell::new(([0; 16], 0));

fn record(name: u8) {
    ORDER.with(|(names, len)| {
        names[*len] = name;
        *len += 1;
    });
}

fn order_is(name: &str, expected: &str) {
    let (names, len) = ORDER.with(core::mem::take);
    let seen = str::from_utf8(&names[..len]).unwrap_or("?");
    check(name, seen == expected, format_args!("{seen}"));
}

#[thread_local]
static LOCAL: Cell<u32> = Cell::new(100);

fn check_priorities() {
    // A higher priority has a lower number and runs at once.
    let high = thread::spawn(&STACKS[0], MAIN_PRIO - 1, || {
        record(b'h');
        1
    })
    .unwrap();
    record(b'm');
    let low = thread::spawn(&STACKS[1], MAIN_PRIO + 1, || {
        record(b'l');
        2
    })
    .unwrap();
    record(b'm');
    let codes = (high.join(), low.join());
    record(b'm');
    order_is("priorities", "hmmlm");
    check("join", codes == (1, 2), format_args!("exit codes {codes:?}"));

    let [a, b] = (*b"ab").map(|name| {
        let stack = &STACKS[usize::from(name - b'a')];
        thread::create(stack, MAIN_PRIO, move || {
            for _ in 0..3 {
                record(name);
                thread::yield_now();
            }
            0
        })
        .unwrap()
    });
    let before = a.thread().status();
    a.thread().start();
    b.thread().start();
    a.join();
    b.join();
    order_is("yield", "ababab");
    check("create", before == Status::Waiting, format_args!("not started: {before:?}"));

    let worker = thread::create(&STACKS[0], MAIN_PRIO + 1, || {
        record(b'w');
        0
    })
    .unwrap();
    let t = worker.thread();
    t.start();
    t.pause();
    t.set_prio(MAIN_PRIO - 1);
    record(b'p');
    t.start();
    record(b's');
    let prio = t.base_prio();
    worker.join();
    order_is("pause and set_prio", "pws");
    check("base prio", prio == MAIN_PRIO - 1, format_args!("{prio}"));

    let queue = thread::spawn(&STACKS[0], MAIN_PRIO - 1, || {
        static QUEUE: WaitQueue = WaitQueue::new();
        QUEUE.block(0) as i32
    })
    .unwrap();
    let busy = thread::spawn(&STACKS[0], MAIN_PRIO, || 0).err();
    let small = thread::spawn(&SMALL_STACK, MAIN_PRIO, || 0).err();
    check(
        "spawn errors",
        busy == Some(SpawnError::StackInUse) && small == Some(SpawnError::StackTooSmall),
        format_args!("{busy:?}, {small:?}"),
    );
    // It stays blocked, so its stack stays taken.
    drop(queue);
}

fn check_thread_locals() {
    LOCAL.set(1);
    let worker = thread::spawn(&STACKS[1], MAIN_PRIO - 1, || {
        let first = LOCAL.get();
        LOCAL.set(2);
        thread::exit(first as i32)
    })
    .unwrap();
    let theirs = worker.join();
    check(
        "thread locals",
        (theirs, LOCAL.get()) == (100, 1),
        format_args!("worker started with {theirs}, main still has {}", LOCAL.get()),
    );
}

/// Fills the registers and the stack with values that a wrong context switch would change.
#[inline(never)]
fn checksum(seed: u32) -> u32 {
    let mut words = [seed; 24];
    for i in 1..words.len() {
        words[i] = black_box(words[i - 1]).wrapping_mul(0x0019_660d).wrapping_add(0x3c6e_f35f);
    }
    black_box(&words).iter().fold(0, |sum, word| sum ^ word)
}

static WAKE: Mailbox<4> = Mailbox::new();
static WOKEN: IrqCell<(u32, u32)> = IrqCell::new((0, 0));

/// A timer interrupt wakes a thread of higher priority while this one works.
fn check_preemption() {
    let worker = thread::spawn(&STACKS[1], MAIN_PRIO - 1, || {
        loop {
            let message = WAKE.recv();
            if message == 0 {
                return 0;
            }
            let sum = checksum(message);
            WOKEN.with(|(n, sums)| {
                *n += 1;
                *sums ^= sum;
            });
        }
    })
    .unwrap();
    irq::set(IRQ_TIMER0, || {
        WAKE.try_send(2);
    });
    irq::enable(IRQ_TIMER0);
    let expected = checksum(1);
    timer::start(0, timer::TIMER_PRESCALER_64, 1000, true);
    let (mut rounds, mut wrong) = (0u32, 0u32);
    while WOKEN.with(|w| w.0) < 100 {
        wrong += u32::from(checksum(1) != expected);
        rounds += 1;
    }
    timer::stop(0);
    irq::disable(IRQ_TIMER0);
    WAKE.try_send(0);
    worker.join();
    let (woken, sums) = WOKEN.with(|w| *w);
    let sums_ok = sums == if woken % 2 == 0 { 0 } else { checksum(2) };
    check(
        "preemption",
        wrong == 0 && sums_ok && rounds > 100,
        format_args!("woken {woken} times during {rounds} rounds, {wrong} wrong results"),
    );
}

fn check_mutex() {
    static LOCK: Mutex<u32> = Mutex::new(0);
    static GO: Mailbox<1> = Mailbox::new();
    let low = thread::spawn(&STACKS[0], MAIN_PRIO + 2, || {
        let mut value = LOCK.lock();
        record(b'l');
        GO.recv();
        *value += 1;
        record(b'u');
        0
    })
    .unwrap();
    // Lets the low thread take the lock.
    thread::sleep_us(2000);
    let taken = LOCK.try_lock().is_none();
    let high = thread::spawn(&STACKS[1], MAIN_PRIO - 2, || {
        *LOCK.lock() *= 10;
        record(b'h');
        0
    })
    .unwrap();
    let inherited = low.thread().prio();
    let base = low.thread().base_prio();
    GO.try_send(0);
    high.join();
    low.join();
    let value = *LOCK.lock();
    order_is("mutex order", "luh");
    check(
        "priority inheritance",
        taken && inherited == MAIN_PRIO - 2 && base == MAIN_PRIO + 2 && value == 10,
        format_args!("runs with {inherited} instead of {base}, value {value}"),
    );

    static NESTED: ReentrantMutex<u32> = ReentrantMutex::new(7);
    let outer = NESTED.lock();
    let inner = NESTED.lock();
    let worker = || {
        thread::spawn(&STACKS[2], MAIN_PRIO - 1, || i32::from(NESTED.try_lock().is_some()))
            .unwrap()
            .join()
    };
    drop(inner);
    let held = worker();
    let value = *outer;
    drop(outer);
    let free = worker();
    check(
        "reentrant mutex",
        (held, free, value) == (0, 1, 7),
        format_args!("others could lock: {held} while held, {free} after"),
    );
}

fn check_condvar() {
    static STATE: Mutex<u32> = Mutex::new(0);
    static CHANGED: CondVar = CondVar::new();
    let workers = [(0, b'c', MAIN_PRIO - 1), (1, b'a', MAIN_PRIO - 3), (2, b'b', MAIN_PRIO - 2)]
        .map(|(i, name, prio)| {
            thread::spawn(&STACKS[i], prio, move || {
                let mut tokens = STATE.lock();
                while *tokens == 0 {
                    tokens = CHANGED.wait(tokens);
                }
                *tokens -= 1;
                record(name);
                0
            })
        });
    // The stack of the thread that stays blocked in `check_priorities` is free only in name.
    if workers.iter().any(Result::is_err) {
        return check("condition variable", false, format_args!("{workers:?}"));
    }
    *STATE.lock() = 1;
    CHANGED.signal();
    record(b'|');
    *STATE.lock() = 2;
    CHANGED.broadcast();
    for worker in workers {
        worker.unwrap().join();
    }
    order_is("condition variable", "a|bc");
}

fn check_mailbox() {
    static BOX: Mailbox<3> = Mailbox::new();
    let sent = [1, 2, 3, 4].map(|n| BOX.try_send(n));
    let got = [(); 4].map(|()| BOX.try_recv());
    check(
        "mailbox",
        sent == [true, true, true, false] && got == [Some(1), Some(2), Some(3), None],
        format_args!("sent {sent:?}, got {got:?}"),
    );
    irq::set(IRQ_VBLANK, || {
        BOX.try_send(u32::from(calico::cpu::in_irq()) + 40);
    });
    irq::enable(IRQ_VBLANK);
    calico::lcd::set_vblank_irq(true);
    let message = BOX.recv();
    irq::clear(IRQ_VBLANK);
    check("mailbox from interrupt", message == 41, format_args!("received {message}"));
}

/// Cycles since the start, counted by timers 0 and 1.
fn cycles() -> u32 {
    loop {
        let high = timer::read(1);
        let low = timer::read(0);
        if timer::read(1) == high {
            return u32::from(high) << 16 | u32::from(low);
        }
    }
}

fn start_cycles() {
    timer::stop(0);
    timer::stop(1);
    timer::start_cascade(1, false);
    // A frequency below the range of the timer gives it its whole period.
    timer::start(0, timer::TIMER_PRESCALER_1, 1, false);
}

static TASK_CALLS: IrqCell<u32> = IrqCell::new(0);

fn count_call() {
    TASK_CALLS.with(|n| *n += 1);
}

fn calls() -> u32 {
    TASK_CALLS.with(core::mem::take)
}

fn check_ticks() {
    start_cycles();
    // 600 ms is more than two periods of the 16-bit tick counter.
    for us in [500, 50_000, 600_000] {
        let (ticks, clock) = (tick::count(), cycles());
        thread::sleep_us(us);
        let (ticks, clock) = (tick::count() - ticks, cycles().wrapping_sub(clock));
        let expected = u64::from(ticks_from_usec(us));
        let exact = us / 1000 * 16777 + us % 1000 * 16;
        check(
            "sleep",
            (expected..expected + expected / 100 + 150).contains(&ticks)
                && clock.abs_diff(exact) < exact / 100 + 10_000,
            format_args!("{us} us: {ticks} of {expected} ticks, {clock} of {exact} cycles"),
        );
    }

    calls();
    let task = TickTask::start(&count_call, ticks_from_usec(1000), ticks_from_usec(1000)).unwrap();
    thread::sleep_us(100_500);
    let periodic = calls();
    task.stop();
    thread::sleep_us(5000);
    let stopped = (calls(), task.is_active());
    task.restart(&count_call, ticks_from_usec(1000), 0);
    let before = task.is_active();
    thread::sleep_us(5000);
    let once = (calls(), task.is_active());
    check(
        "tick tasks",
        (99..=101).contains(&periodic) && stopped == (0, false) && before && once == (1, false),
        format_args!("{periodic} periodic calls, stopped {stopped:?}, once {once:?}"),
    );
    drop(task);

    // Sleepers wake in the order of their times, not of their priorities.
    let workers = [(0, b'3', 30_000), (1, b'1', 10_000), (2, b'2', 20_000)].map(|(i, name, us)| {
        thread::spawn(&STACKS[i], MAIN_PRIO - 1, move || {
            thread::sleep_us(us);
            record(name);
            0
        })
        .unwrap()
    });
    for worker in workers {
        worker.join();
    }
    order_is("sleepers", "123");

    let timer = thread::Timer::start_hz(100).unwrap();
    let start = tick::count();
    for _ in 0..10 {
        timer.wait();
    }
    let elapsed = tick::count() - start;
    let expected = 10 * u64::from(ticks_from_hz(100));
    check(
        "thread timer",
        elapsed.abs_diff(expected) < 150,
        format_args!("10 periods took {elapsed} of {expected} ticks"),
    );
    timer::stop(0);
    timer::stop(1);
}

pub fn check_all() {
    let size = thread::local_storage_size();
    let at = (&raw const STACKS) as usize as u32;
    check(
        "thread stacks",
        (MM_IWRAM..MM_IWRAM + MM_IWRAM_SZ).contains(&at) && size >= 4,
        format_args!("at {at:#010x}, {size} bytes of thread locals"),
    );
    check_thread_locals();
    check_mutex();
    check_condvar();
    check_mailbox();
    check_preemption();
    check_ticks();
    check_priorities();
}
