// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Tasks sorted by the tick at which they run next.
//!
//! Times are the low 32 bits of the tick counter and compare with wrap-around, so a task can be
//! at most `i32::MAX` ticks away.

/// Frequency of the bus clock in Hz.
const SYSTEM_CLOCK: u32 = if cfg!(calico_gba) { 0x100_0000 } else { 0x1ff61fe };

/// Frequency of the tick counter in Hz.
pub const TICK_FREQ: u32 = SYSTEM_CLOCK / 64;

#[doc(alias = "ticksFromUsec")]
pub const fn ticks_from_usec(us: u32) -> u32 {
    (us as u64 * TICK_FREQ as u64 / 1_000_000) as u32
}

/// Period of `hz` in ticks, rounded to the nearest tick. `hz` must not be 0.
#[doc(alias = "ticksFromHz")]
pub const fn ticks_from_hz(hz: u32) -> u32 {
    (TICK_FREQ + hz / 2) / hz
}

/// Combines the overflow count with the hardware counter. `overflowed` tells that an overflow
/// interrupt is pending that `high` does not include yet.
pub const fn combine_count(high: u64, low: u16, overflowed: bool) -> u64 {
    let missed = overflowed && low & 0x8000 == 0;
    (high + missed as u64) << 16 | low as u64
}

/// Start value of an up-counting 16-bit timer that has to overflow at `target`. Targets that are
/// too far away give a full period, after which the timer is programmed again.
pub const fn timer_preload(target: u32, now: u32) -> u16 {
    let diff = target.wrapping_sub(now) as i32;
    if diff <= 0 {
        u16::MAX
    } else if diff < 0x1_0000 {
        (diff as u16).wrapping_neg()
    } else {
        0
    }
}

const fn is_before(a: u32, b: u32) -> bool {
    b.wrapping_sub(a) as i32 > 0
}

#[derive(Clone, Copy)]
struct Task<F> {
    next: Option<u8>,
    target: u32,
    period: u32,
    callback: Option<F>,
}

/// Queue of up to `N` tasks (at most 255), each named by its index.
pub struct TickQueue<F, const N: usize> {
    tasks: [Task<F>; N],
    first: Option<u8>,
}

impl<F: Copy, const N: usize> Default for TickQueue<F, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<F: Copy, const N: usize> TickQueue<F, N> {
    pub const fn new() -> Self {
        assert!(N <= u8::MAX as usize);
        Self { tasks: [Task { next: None, target: 0, period: 0, callback: None }; N], first: None }
    }

    /// Whether the task is scheduled.
    pub fn is_active(&self, index: usize) -> bool {
        self.tasks[index].callback.is_some()
    }

    /// Tick at which the first task runs.
    pub fn deadline(&self) -> Option<u32> {
        self.first.map(|t| self.tasks[usize::from(t)].target)
    }

    /// Schedules a task, replacing its old schedule. A `period` of 0 runs it once. Returns
    /// whether the timer has to be programmed again.
    pub fn start(&mut self, index: usize, callback: F, target: u32, period: u32) -> bool {
        let old = self.deadline();
        self.unlink(index);
        self.tasks[index] = Task { next: None, target, period, callback: Some(callback) };
        self.link(index);
        self.first == Some(index as u8) || self.deadline() != old
    }

    /// Removes a task. Returns whether the timer has to be programmed again.
    pub fn stop(&mut self, index: usize) -> bool {
        let was_first = self.first == Some(index as u8);
        self.unlink(index);
        self.tasks[index].callback = None;
        was_first
    }

    /// Takes the next task that is due at `now`. Periodic tasks are scheduled again right away, so
    /// a callback can stop or restart its own task.
    pub fn pop_due(&mut self, now: u32) -> Option<(usize, F)> {
        let index = usize::from(self.first?);
        let task = self.tasks[index];
        if is_before(now, task.target) {
            return None;
        }
        self.unlink(index);
        if task.period != 0 {
            self.tasks[index].target = task.target.wrapping_add(task.period);
            self.link(index);
        } else {
            self.tasks[index].callback = None;
        }
        Some((index, task.callback?))
    }

    fn link(&mut self, index: usize) {
        let target = self.tasks[index].target;
        let mut prev = None;
        let mut cursor = self.first;
        while let Some(t) = cursor {
            let task = &self.tasks[usize::from(t)];
            if !is_before(task.target, target) {
                break;
            }
            prev = cursor;
            cursor = task.next;
        }
        self.tasks[index].next = cursor;
        self.set_next(prev, Some(index as u8));
    }

    fn unlink(&mut self, index: usize) {
        let mut prev = None;
        let mut cursor = self.first;
        while let Some(t) = cursor {
            let next = self.tasks[usize::from(t)].next;
            if usize::from(t) == index {
                self.set_next(prev, next);
                return;
            }
            prev = cursor;
            cursor = next;
        }
    }

    fn set_next(&mut self, prev: Option<u8>, next: Option<u8>) {
        match prev {
            Some(prev) => self.tasks[usize::from(prev)].next = next,
            None => self.first = next,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Queue = TickQueue<char, 4>;

    #[test]
    fn conversions_match_upstream() {
        assert_eq!(TICK_FREQ, 523_655);
        assert_eq!(ticks_from_usec(1_000_000), 523_655);
        assert_eq!(ticks_from_usec(1000), 523);
        assert_eq!(ticks_from_usec(u32::MAX), 2_249_081_098);
        assert_eq!(ticks_from_hz(60), 8728);
        assert_eq!(ticks_from_hz(TICK_FREQ), 1);
    }

    #[test]
    fn pending_overflow_is_counted_once() {
        assert_eq!(combine_count(1, 0x0005, false), 0x1_0005);
        assert_eq!(combine_count(1, 0x0005, true), 0x2_0005);
        assert_eq!(combine_count(1, 0xffff, true), 0x1_ffff);
    }

    #[test]
    fn preload_covers_all_distances() {
        assert_eq!(timer_preload(100, 100), 0xffff);
        assert_eq!(timer_preload(90, 100), 0xffff);
        assert_eq!(timer_preload(101, 100), 0xffff);
        assert_eq!(timer_preload(0x1_0063, 100), 1);
        assert_eq!(timer_preload(0x1_0064, 100), 0);
        assert_eq!(timer_preload(5, u32::MAX - 4), 0xfff6);
    }

    #[test]
    fn tasks_run_in_order_of_their_target() {
        let mut q = Queue::new();
        assert!(q.start(0, 'a', 30, 0));
        assert!(q.start(1, 'b', 10, 0));
        assert!(!q.start(2, 'c', 20, 0));
        assert_eq!(q.pop_due(9), None);
        assert_eq!(q.pop_due(25), Some((1, 'b')));
        assert_eq!(q.pop_due(25), Some((2, 'c')));
        assert_eq!(q.pop_due(25), None);
        assert_eq!((q.deadline(), q.is_active(1), q.is_active(0)), (Some(30), false, true));
    }

    #[test]
    fn order_survives_counter_wrap() {
        let mut q = Queue::new();
        q.start(0, 'a', 5, 0);
        q.start(1, 'b', u32::MAX - 5, 0);
        assert_eq!(q.pop_due(u32::MAX), Some((1, 'b')));
        assert_eq!(q.pop_due(u32::MAX), None);
        assert_eq!(q.pop_due(5), Some((0, 'a')));
    }

    #[test]
    fn periodic_tasks_keep_their_phase() {
        let mut q = Queue::new();
        q.start(0, 'a', 10, 10);
        assert_eq!(q.pop_due(13), Some((0, 'a')));
        assert_eq!(q.deadline(), Some(20));
        assert_eq!(q.pop_due(31), Some((0, 'a')));
        assert_eq!(q.pop_due(31), Some((0, 'a')));
        assert_eq!(q.pop_due(31), None);
        assert!(q.stop(0));
        assert!(!q.stop(0));
        assert_eq!(q.deadline(), None);
    }

    #[test]
    fn restarting_moves_a_task() {
        let mut q = Queue::new();
        q.start(0, 'a', 10, 0);
        q.start(1, 'b', 20, 0);
        assert!(q.start(0, 'c', 30, 0));
        assert_eq!(q.pop_due(40), Some((1, 'b')));
        assert_eq!(q.pop_due(40), Some((0, 'c')));
        assert_eq!(q.pop_due(40), None);
    }
}
