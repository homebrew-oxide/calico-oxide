// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Scheduling decisions: run list, wait queues, priority inheritance and deferred switches.
//!
//! Nothing here touches hardware. Every operation updates the state and returns the thread that
//! should run next, and the caller performs the context switch with interrupts masked.

#![no_std]
#![forbid(unsafe_code)]

pub mod ticks;

/// Highest priority. Lower numbers run first.
#[doc(alias = "THREAD_MAX_PRIO")]
pub const MAX_PRIO: u8 = 0x00;
/// Lowest priority that a thread can have.
#[doc(alias = "THREAD_MIN_PRIO")]
pub const MIN_PRIO: u8 = 0x3f;
/// Default priority of the main thread.
#[doc(alias = "MAIN_THREAD_PRIO")]
pub const MAIN_PRIO: u8 = 0x1c;

/// Number of threads that can exist at once, including the main and idle threads.
pub const MAX_THREADS: usize = 32;

/// Index of a thread in the scheduler.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ThreadId(u8);

impl ThreadId {
    pub const MAIN: Self = Self(0);
    pub const IDLE: Self = Self(1);

    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

#[doc(alias = "ThrStatus")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Uninitialized,
    Finished,
    Running,
    Waiting,
    WaitingOnMutex,
}

/// Identity of a wait queue.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Queue {
    /// A queue named by a unique value, normally the address of the object that owns it.
    Key(usize),
    /// Threads that wait for a mutex held by this thread.
    HeldBy(ThreadId),
}

/// Condition that a waiting thread's token has to meet.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Match {
    Value(u32),
    Mask(u32),
}

impl Match {
    fn accepts(self, token: u32) -> bool {
        match self {
            Self::Value(value) => token == value,
            Self::Mask(mask) => token & mask != 0,
        }
    }
}

/// CPU mode in which a switch is requested.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Thread,
    Irq,
}

/// The current thread does not own the mutex.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotOwner;

#[derive(Clone, Copy)]
struct Tcb {
    next: Option<ThreadId>,
    status: Status,
    prio: u8,
    base_prio: u8,
    pause: u8,
    queue: Option<Queue>,
    /// Orders threads of equal priority within a queue.
    arrival: u32,
    token: u32,
    exit_code: i32,
}

impl Tcb {
    const UNUSED: Self = Self {
        next: None,
        status: Status::Uninitialized,
        prio: 0,
        base_prio: 0,
        pause: 0,
        queue: None,
        arrival: 0,
        token: 0,
        exit_code: 0,
    };

    const fn runnable(prio: u8, next: Option<ThreadId>) -> Self {
        Self { next, status: Status::Running, prio, base_prio: prio, ..Self::UNUSED }
    }
}

#[doc(alias = "ThrSchedState")]
pub struct Scheduler {
    threads: [Tcb; MAX_THREADS],
    first: Option<ThreadId>,
    current: ThreadId,
    deferred: Option<ThreadId>,
    arrivals: u32,
    irq_wait: [u32; 2],
}

impl Default for Scheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl Scheduler {
    /// Creates the state in which the main thread runs and only the idle thread exists besides it.
    pub const fn new() -> Self {
        let mut threads = [Tcb::UNUSED; MAX_THREADS];
        threads[ThreadId::MAIN.index()] = Tcb::runnable(MAIN_PRIO, Some(ThreadId::IDLE));
        threads[ThreadId::IDLE.index()] = Tcb::runnable(MIN_PRIO + 1, None);
        Self {
            threads,
            first: Some(ThreadId::MAIN),
            current: ThreadId::MAIN,
            deferred: None,
            arrivals: 0,
            irq_wait: [0; 2],
        }
    }

    pub fn current(&self) -> ThreadId {
        self.current
    }

    pub fn status(&self, t: ThreadId) -> Status {
        self.get(t).status
    }

    /// Priority including inheritance.
    pub fn prio(&self, t: ThreadId) -> u8 {
        self.get(t).prio
    }

    /// Priority without inheritance.
    pub fn base_prio(&self, t: ThreadId) -> u8 {
        self.get(t).base_prio
    }

    /// Result of the last [`Self::block`] of `t`: 0 when cancelled, 1 when woken by value, the
    /// matched bits when woken by mask.
    pub fn token(&self, t: ThreadId) -> u32 {
        self.get(t).token
    }

    pub fn exit_code(&self, t: ThreadId) -> Option<i32> {
        let tcb = self.get(t);
        (tcb.status == Status::Finished).then_some(tcb.exit_code)
    }

    /// Adds a paused thread. Returns `None` when all slots are in use.
    pub fn create(&mut self, prio: u8) -> Option<ThreadId> {
        let index = self.threads.iter().position(|t| t.status == Status::Uninitialized)?;
        let t = ThreadId(index as u8);
        let prio = prio & MIN_PRIO;
        *self.get_mut(t) =
            Tcb { status: Status::Waiting, prio, base_prio: prio, pause: 1, ..Tcb::UNUSED };
        self.enqueue(t);
        Some(t)
    }

    /// Frees the slot of a finished thread. Returns `false` if the thread is still alive.
    pub fn release(&mut self, t: ThreadId) -> bool {
        let finished = self.status(t) == Status::Finished;
        if finished {
            *self.get_mut(t) = Tcb::UNUSED;
        }
        finished
    }

    /// Undoes one pause. Returns the thread to switch to, if any.
    pub fn start(&mut self, t: ThreadId) -> Option<ThreadId> {
        let tcb = self.get_mut(t);
        if tcb.pause == 0 {
            return None;
        }
        tcb.pause -= 1;
        if tcb.pause != 0 || tcb.queue.is_some() {
            return None;
        }
        tcb.status = Status::Running;
        if t != self.current {
            return self.preempting(Some(t));
        }
        // The current thread can only be paused here if an interrupt handler paused it, so the
        // switch away from it is still pending.
        if self.deferred.is_some_and(|d| self.prio(t) < self.prio(d)) {
            self.deferred = None;
        }
        None
    }

    /// Pauses a thread. Pauses nest. Returns the thread to switch to, if any.
    pub fn pause(&mut self, t: ThreadId) -> Option<ThreadId> {
        let tcb = self.get_mut(t);
        let already_paused = tcb.pause != 0;
        tcb.pause = tcb.pause.wrapping_add(1);
        if already_paused || tcb.status != Status::Running {
            return None;
        }
        tcb.status = Status::Waiting;
        tcb.queue = None;
        if t == self.current {
            return Some(self.first_runnable());
        }
        if self.deferred == Some(t) {
            let next = self.first_runnable();
            self.deferred = (next != self.current).then_some(next);
        }
        None
    }

    /// Changes the base priority. Returns the thread to switch to, if any. Threads that do not
    /// exist or have finished stay as they are.
    pub fn set_prio(&mut self, t: ThreadId, prio: u8) -> Option<ThreadId> {
        if matches!(self.status(t), Status::Uninitialized | Status::Finished) {
            return None;
        }
        let current = self.current;
        let old = self.prio(current);
        self.get_mut(t).base_prio = prio & MIN_PRIO;
        self.update_dynamic_prio(t);

        let next = if t == current {
            (self.prio(current) > old).then(|| self.first_runnable())
        } else {
            (self.status(t) == Status::Running).then_some(t)
        };
        self.preempting(next)
    }

    /// Finishes the current thread, wakes the threads in `joiners` that wait for `token`, and
    /// makes the returned thread current.
    pub fn exit(&mut self, code: i32, joiners: Queue, token: u32) -> ThreadId {
        let current = self.current;
        self.dequeue(current);
        let tcb = self.get_mut(current);
        tcb.status = Status::Finished;
        tcb.prio = MAX_PRIO;
        tcb.exit_code = code;
        self.unblock_all(joiners, Match::Value(token));
        self.current = self.first_runnable();
        self.current
    }

    /// Picks the thread that runs when the current one yields.
    pub fn yield_now(&self) -> Option<ThreadId> {
        let current = self.get(self.current);
        let next = self
            .runnable_from(current.next)
            .filter(|&t| self.prio(t) <= current.prio)
            .unwrap_or_else(|| self.first_runnable());
        (next != self.current).then_some(next)
    }

    /// Puts the current thread to sleep in `queue` and returns the thread to switch to.
    pub fn block(&mut self, queue: Queue, token: u32) -> ThreadId {
        self.wait(queue, token, Status::Waiting);
        self.first_runnable()
    }

    /// Wakes the first thread in `queue` that matches.
    pub fn unblock_one(&mut self, queue: Queue, cond: Match) -> Option<ThreadId> {
        let t = self.next_waiter(queue, |tcb| cond.accepts(tcb.token));
        let woken = t.filter(|&t| self.wake(t, cond));
        self.preempting(woken)
    }

    /// Wakes every thread in `queue` that matches.
    pub fn unblock_all(&mut self, queue: Queue, cond: Match) -> Option<ThreadId> {
        let mut first = None;
        while let Some(t) = self.next_waiter(queue, |tcb| cond.accepts(tcb.token)) {
            if self.wake(t, cond) && first.is_none() {
                first = Some(t);
            }
        }
        self.preempting(first)
    }

    /// Wakes `t` with token 0 if it waits in `queue`.
    pub fn cancel(&mut self, queue: Queue, t: ThreadId) -> Option<ThreadId> {
        let tcb = self.get_mut(t);
        if tcb.status != Status::Waiting || tcb.queue != Some(queue) {
            return None;
        }
        tcb.queue = None;
        tcb.token = 0;
        if tcb.pause != 0 {
            return None;
        }
        tcb.status = Status::Running;
        self.preempting(Some(t))
    }

    /// Takes the mutex, or waits for its owner. Returns the thread to switch to when it has to
    /// wait. Ownership is handed over before the waiting thread runs again.
    pub fn lock(&mut self, owner: &mut Option<ThreadId>, mutex: u32) -> Option<ThreadId> {
        let current = self.current;
        let Some(holder) = *owner else {
            *owner = Some(current);
            return None;
        };
        self.wait(Queue::HeldBy(holder), mutex, Status::WaitingOnMutex);
        if self.prio(current) < self.prio(holder) {
            self.update_dynamic_prio(holder);
            if self.status(holder) == Status::Running {
                return Some(holder);
            }
        }
        Some(self.first_runnable())
    }

    /// Hands the mutex to its first waiter. Returns the thread to switch to, if any.
    pub fn unlock(
        &mut self,
        owner: &mut Option<ThreadId>,
        mutex: u32,
    ) -> Result<Option<ThreadId>, NotOwner> {
        let current = self.current;
        let old = self.prio(current);
        self.hand_over(owner, mutex)?;
        if old < self.prio(current) {
            let next = self.first_runnable();
            return Ok((next != current).then_some(next));
        }
        Ok(None)
    }

    /// Releases the mutex and puts the current thread to sleep in `queue`. The caller has to lock
    /// the mutex again once the thread runs.
    pub fn wait_condvar(
        &mut self,
        owner: &mut Option<ThreadId>,
        mutex: u32,
        queue: Queue,
        token: u32,
    ) -> Result<ThreadId, NotOwner> {
        self.hand_over(owner, mutex)?;
        Ok(self.block(queue, token))
    }

    /// Applies a switch. In thread mode the target becomes current and is returned. In interrupt
    /// mode the switch is remembered until [`Self::take_deferred`].
    pub fn switch_to(&mut self, t: ThreadId, mode: Mode) -> Option<ThreadId> {
        match mode {
            Mode::Thread => {
                self.current = t;
                Some(t)
            }
            Mode::Irq => {
                if self.deferred.is_none_or(|d| self.prio(t) < self.prio(d)) {
                    self.deferred = Some(t);
                }
                None
            }
        }
    }

    /// Makes the deferred thread current when an interrupt handler ends.
    #[inline(always)]
    pub fn take_deferred(&mut self) -> Option<ThreadId> {
        let t = self.deferred.take()?;
        self.current = t;
        Some(t)
    }

    /// Records that a thread waits for the interrupts in `mask` of controller `bank`.
    pub fn expect_irqs(&mut self, bank: usize, mask: u32) {
        self.irq_wait[bank] |= mask;
    }

    /// Wakes the threads in `queue` that wait for the interrupts in `mask`. Returns the bits that
    /// were waited for, which the caller clears from the pending flags.
    #[inline(always)]
    pub fn irq_raised(&mut self, bank: usize, mask: u32, queue: Queue) -> u32 {
        let hit = self.irq_wait[bank] & mask;
        if hit != 0 {
            self.irq_wait[bank] &= !hit;
            if let Some(t) = self.unblock_all(queue, Match::Mask(hit)) {
                self.switch_to(t, Mode::Irq);
            }
        }
        hit
    }

    fn get(&self, t: ThreadId) -> &Tcb {
        &self.threads[t.index()]
    }

    fn get_mut(&mut self, t: ThreadId) -> &mut Tcb {
        &mut self.threads[t.index()]
    }

    fn list(&self, from: Option<ThreadId>) -> impl Iterator<Item = ThreadId> + '_ {
        core::iter::successors(from, |&t| self.get(t).next)
    }

    fn runnable_from(&self, from: Option<ThreadId>) -> Option<ThreadId> {
        self.list(from).find(|&t| self.status(t) == Status::Running)
    }

    fn first_runnable(&self) -> ThreadId {
        self.runnable_from(self.first).unwrap_or(ThreadId::IDLE)
    }

    fn preempting(&self, t: Option<ThreadId>) -> Option<ThreadId> {
        t.filter(|&t| self.prio(t) < self.prio(self.current))
    }

    fn enqueue(&mut self, t: ThreadId) {
        let prio = self.prio(t);
        let after = self.list(self.first).take_while(|&o| self.prio(o) <= prio).last();
        let slot = match after {
            Some(prev) => &mut self.get_mut(prev).next,
            None => &mut self.first,
        };
        let next = slot.replace(t);
        self.get_mut(t).next = next;
    }

    fn dequeue(&mut self, t: ThreadId) {
        let next = self.get(t).next;
        if self.first == Some(t) {
            self.first = next;
            return;
        }
        let prev = self.list(self.first).find(|&o| self.get(o).next == Some(t));
        if let Some(prev) = prev {
            self.get_mut(prev).next = next;
        }
    }

    fn join_queue(&mut self, t: ThreadId, queue: Queue) {
        self.arrivals = self.arrivals.wrapping_add(1);
        let arrival = self.arrivals;
        let tcb = self.get_mut(t);
        tcb.queue = Some(queue);
        tcb.arrival = arrival;
    }

    fn wait(&mut self, queue: Queue, token: u32, status: Status) {
        let current = self.current;
        let tcb = self.get_mut(current);
        tcb.status = status;
        tcb.token = token;
        self.join_queue(current, queue);
    }

    fn next_waiter(&self, queue: Queue, accept: impl Fn(&Tcb) -> bool) -> Option<ThreadId> {
        let now = self.arrivals;
        self.list(self.first)
            .filter(|&t| self.get(t).queue == Some(queue) && accept(self.get(t)))
            .min_by_key(|&t| {
                let tcb = self.get(t);
                (tcb.prio, u32::MAX - now.wrapping_sub(tcb.arrival))
            })
    }

    /// Returns whether the thread can run now.
    fn wake(&mut self, t: ThreadId, cond: Match) -> bool {
        let tcb = self.get_mut(t);
        tcb.queue = None;
        tcb.token = match cond {
            Match::Value(_) => 1,
            Match::Mask(mask) => tcb.token & mask,
        };
        if tcb.pause == 0 {
            tcb.status = Status::Running;
        }
        tcb.pause == 0
    }

    fn update_dynamic_prio(&mut self, mut t: ThreadId) {
        loop {
            let inherited = self.next_waiter(Queue::HeldBy(t), |_| true).map(|w| self.prio(w));
            let base = self.base_prio(t);
            let prio = inherited.map_or(base, |p| p.min(base));
            if self.prio(t) == prio {
                return;
            }
            self.dequeue(t);
            self.get_mut(t).prio = prio;
            self.enqueue(t);

            if self.status(t) == Status::Running {
                return;
            }
            let Some(queue) = self.get(t).queue else { return };
            self.join_queue(t, queue);
            match queue {
                Queue::HeldBy(holder) => t = holder,
                Queue::Key(_) => return,
            }
        }
    }

    fn hand_over(&mut self, owner: &mut Option<ThreadId>, mutex: u32) -> Result<(), NotOwner> {
        let current = self.current;
        if *owner != Some(current) {
            return Err(NotOwner);
        }
        let held = Queue::HeldBy(current);
        let heir = self.next_waiter(held, |tcb| tcb.token == mutex);
        *owner = heir;
        let Some(heir) = heir else { return Ok(()) };

        let tcb = self.get_mut(heir);
        tcb.queue = None;
        tcb.status = if tcb.pause == 0 { Status::Running } else { Status::Waiting };
        while let Some(t) = self.next_waiter(held, |tcb| tcb.token == mutex) {
            self.join_queue(t, Queue::HeldBy(heir));
        }
        self.update_dynamic_prio(current);
        self.update_dynamic_prio(heir);
        Ok(())
    }
}

/// Outcome of checking the pending interrupt flags before waiting.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct IrqCheck {
    /// New value of the pending flags.
    pub flags: u32,
    /// Interrupts that already happened, when the caller does not have to wait.
    pub ready: Option<u32>,
}

/// Consumes the pending `flags` selected by `mask`. With `next` set, old interrupts are dropped
/// and the caller always waits.
pub fn check_irq_flags(flags: u32, mask: u32, next: bool) -> IrqCheck {
    let hit = flags & mask;
    IrqCheck { flags: flags & !hit, ready: (hit != 0 && !next).then_some(hit) }
}

#[cfg(test)]
mod tests;
