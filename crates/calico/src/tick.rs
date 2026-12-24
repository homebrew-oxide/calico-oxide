// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Tick counter and tasks that run at a certain tick.
//!
//! The counter uses hardware timers 2 and 3, and starts with the first use of this module.

use calico_abi::{irq::*, timer::*};
use calico_hw::{cell::IrqCell, irq, kernel, regs};
use calico_sched::{MAX_THREADS, Match, Queue, ticks::*};

pub use calico_sched::ticks::{TICK_FREQ, ticks_from_hz, ticks_from_usec};

/// Runs in interrupt mode when a task is due.
#[doc(alias = "TickTaskFn")]
pub type Callback = &'static (dyn Fn() + Sync);

/// Number of [`TickTask`]s that can exist at once.
pub const MAX_TASKS: usize = 32;

/// All [`MAX_TASKS`] tasks exist.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TooManyTasks;

impl core::fmt::Display for TooManyTasks {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("too many tick tasks")
    }
}

impl core::error::Error for TooManyTasks {}

#[derive(Clone, Copy)]
enum Action {
    WakeWaiters,
    Call(Callback),
}

struct Ticks {
    /// The first entries belong to sleeping threads, by thread number.
    queue: TickQueue<Action, { MAX_THREADS + MAX_TASKS }>,
    overflows: u64,
    used: u32,
    running: bool,
}

static TICKS: IrqCell<Ticks> =
    IrqCell::new(Ticks { queue: TickQueue::new(), overflows: 0, used: 0, running: false });

/// Address of a static names the queue of all threads that wait for a tick.
fn waiters() -> Queue {
    Queue::Key(&raw const TICKS as usize)
}

const RUN: u16 = (TIMER_PRESCALER_64 | TIMER_ENABLE | TIMER_ENABLE_IRQ) as u16;

impl Ticks {
    fn count(&self) -> u64 {
        let low = regs::timer_count(2).read();
        combine_count(self.overflows, low, irq::pending() & IRQ_TIMER2 != 0)
    }

    fn program(&self) {
        regs::timer_control(3).write(0);
        if let Some(target) = self.queue.deadline() {
            regs::timer_count(3).write(timer_preload(target, self.count() as u32));
            regs::timer_control(3).write(RUN);
        }
    }

    fn ensure_running(&mut self) {
        if self.running {
            return;
        }
        self.running = true;
        regs::timer_control(2).write(0);
        regs::timer_count(2).write(0);
        regs::timer_control(2).write(RUN);
        regs::timer_control(3).write(0);
        irq::set(IRQ_TIMER2, || TICKS.with(|t| t.overflows += 1));
        irq::set(IRQ_TIMER3, run_due_tasks);
        irq::enable(IRQ_TIMER2 | IRQ_TIMER3);
    }

    fn start(&mut self, index: usize, action: Action, delay: u32, period: u32) {
        self.ensure_running();
        let target = (self.count() as u32).wrapping_add(delay);
        if self.queue.start(index, action, target, period) {
            self.program();
        }
    }

    fn stop(&mut self, index: usize) {
        if self.queue.stop(index) {
            self.program();
        }
    }
}

fn run_due_tasks() {
    while let Some((index, action)) = TICKS.with(|t| t.queue.pop_due(t.count() as u32)) {
        match action {
            Action::WakeWaiters => kernel::unblock_all(waiters(), Match::Value(index as u32)),
            Action::Call(callback) => callback(),
        }
    }
    TICKS.with(|t| t.program());
}

/// Starts the counter. Everything else here does this on its own, except for [`count`].
#[doc(alias = "tickInit")]
pub fn init() {
    TICKS.with(Ticks::ensure_running);
}

/// Ticks since [`init`].
#[doc(alias = "tickGetCount")]
pub fn count() -> u64 {
    TICKS.with(|t| t.count())
}

pub(crate) fn sleep(ticks: u32) {
    let _guard = calico_hw::cpu::IrqGuard::new();
    let slot = kernel::current().index();
    TICKS.with(|t| t.start(slot, Action::WakeWaiters, ticks, 0));
    kernel::block(waiters(), slot as u32);
}

/// Task that runs a callback once or periodically. Dropping it stops it.
#[derive(Debug)]
pub struct TickTask {
    index: usize,
}

impl TickTask {
    fn with_action(action: Action, delay: u32, period: u32) -> Result<Self, TooManyTasks> {
        TICKS.with(|t| {
            let free = t.used.trailing_ones() as usize;
            if free == MAX_TASKS {
                return Err(TooManyTasks);
            }
            t.used |= 1 << free;
            let index = MAX_THREADS + free;
            t.start(index, action, delay, period);
            Ok(Self { index })
        })
    }

    /// Runs `callback` in interrupt mode after `delay` ticks, then every `period` ticks unless
    /// that is 0.
    #[doc(alias = "tickTaskStart")]
    pub fn start(callback: Callback, delay: u32, period: u32) -> Result<Self, TooManyTasks> {
        Self::with_action(Action::Call(callback), delay, period)
    }

    pub(crate) fn start_waking(period: u32) -> Result<Self, TooManyTasks> {
        Self::with_action(Action::WakeWaiters, period, period)
    }

    pub(crate) fn wait(&self) {
        kernel::block(waiters(), self.index as u32);
    }

    /// Starts over with a new schedule.
    pub fn restart(&self, callback: Callback, delay: u32, period: u32) {
        TICKS.with(|t| t.start(self.index, Action::Call(callback), delay, period));
    }

    /// Keeps the task from running until [`Self::restart`].
    #[doc(alias = "tickTaskStop")]
    pub fn stop(&self) {
        TICKS.with(|t| t.stop(self.index));
    }

    /// Whether the task will run again.
    pub fn is_active(&self) -> bool {
        TICKS.with(|t| t.queue.is_active(self.index))
    }
}

impl Drop for TickTask {
    fn drop(&mut self) {
        TICKS.with(|t| {
            t.stop(self.index);
            t.used &= !(1 << (self.index - MAX_THREADS));
        });
    }
}
