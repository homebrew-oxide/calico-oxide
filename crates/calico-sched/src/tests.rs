// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
use super::*;

const Q: Queue = Queue::Key(0x100);
const JOIN: Queue = Queue::Key(0x200);
const M: u32 = 0x1000;

fn spawn(s: &mut Scheduler, prio: u8) -> ThreadId {
    let t = s.create(prio).unwrap();
    if let Some(next) = s.start(t) {
        s.switch_to(next, Mode::Thread);
    }
    t
}

fn run(s: &mut Scheduler, t: Option<ThreadId>) {
    if let Some(t) = t {
        s.switch_to(t, Mode::Thread);
    }
}

fn block(s: &mut Scheduler, token: u32) {
    let next = s.block(Q, token);
    s.switch_to(next, Mode::Thread);
}

#[test]
fn starting_a_higher_priority_thread_preempts() {
    let mut s = Scheduler::new();
    let low = spawn(&mut s, 0x20);
    let equal = spawn(&mut s, MAIN_PRIO);
    assert_eq!(s.current(), ThreadId::MAIN);
    let high = spawn(&mut s, 0x10);
    assert_eq!(s.current(), high);
    block(&mut s, 1);
    assert_eq!(s.current(), ThreadId::MAIN);
    block(&mut s, 1);
    assert_eq!(s.current(), equal);
    block(&mut s, 1);
    assert_eq!(s.current(), low);
    block(&mut s, 1);
    assert_eq!(s.current(), ThreadId::IDLE);
}

#[test]
fn priority_is_masked_like_upstream() {
    let mut s = Scheduler::new();
    let t = s.create(0x7f).unwrap();
    assert_eq!(s.prio(t), 0x3f);
}

#[test]
fn yield_rotates_between_equal_priorities_only() {
    let mut s = Scheduler::new();
    spawn(&mut s, 0x20);
    assert_eq!(s.yield_now(), None);
    let a = spawn(&mut s, MAIN_PRIO);
    let b = spawn(&mut s, MAIN_PRIO);
    for expected in [a, b, ThreadId::MAIN, a] {
        let next = s.yield_now();
        run(&mut s, next);
        assert_eq!(s.current(), expected);
    }
}

#[test]
fn unblock_by_value_wakes_in_priority_then_arrival_order() {
    let mut s = Scheduler::new();
    let a = spawn(&mut s, 0x12);
    block(&mut s, 7);
    let b = spawn(&mut s, 0x12);
    block(&mut s, 7);
    let c = spawn(&mut s, 0x11);
    block(&mut s, 7);
    let other = spawn(&mut s, 0x10);
    block(&mut s, 8);
    assert_eq!(s.current(), ThreadId::MAIN);
    assert_eq!(s.unblock_one(Q, Match::Value(9)), None);
    assert_eq!(s.unblock_one(Q, Match::Value(7)), Some(c));
    assert_eq!(s.token(c), 1);
    assert_eq!(s.unblock_one(Q, Match::Value(7)), Some(a));
    assert_eq!(s.unblock_one(Q, Match::Value(7)), Some(b));
    assert_eq!(s.status(other), Status::Waiting);
}

#[test]
fn unblock_by_mask_returns_matched_bits() {
    let mut s = Scheduler::new();
    let a = spawn(&mut s, 0x12);
    block(&mut s, 0b0110);
    let b = spawn(&mut s, 0x11);
    block(&mut s, 0b1000);
    assert_eq!(s.unblock_all(Q, Match::Mask(0b0011)), Some(a));
    assert_eq!(s.token(a), 0b0010);
    assert_eq!(s.status(b), Status::Waiting);
}

#[test]
fn unblocking_a_lower_priority_thread_does_not_switch() {
    let mut s = Scheduler::new();
    let high = spawn(&mut s, 0x10);
    let low = spawn(&mut s, 0x20);
    block(&mut s, 1);
    assert_eq!(s.current(), ThreadId::MAIN);
    block(&mut s, 2);
    assert_eq!(s.current(), low);
    block(&mut s, 3);
    let next = s.unblock_one(Q, Match::Value(1));
    run(&mut s, next);
    assert_eq!(s.current(), high);
    assert_eq!(s.unblock_one(Q, Match::Value(3)), None);
    assert_eq!(s.status(low), Status::Running);
}

#[test]
fn cancel_only_applies_to_the_right_queue() {
    let mut s = Scheduler::new();
    let t = spawn(&mut s, 0x10);
    block(&mut s, 5);
    assert_eq!(s.cancel(JOIN, t), None);
    assert_eq!(s.status(t), Status::Waiting);
    assert_eq!(s.cancel(Q, t), Some(t));
    assert_eq!(s.token(t), 0);
    assert_eq!(s.cancel(Q, t), None);
}

#[test]
fn paused_thread_leaves_its_queue_but_does_not_run() {
    let mut s = Scheduler::new();
    let t = spawn(&mut s, 0x10);
    block(&mut s, 5);
    assert_eq!(s.pause(t), None);
    assert_eq!(s.unblock_one(Q, Match::Value(5)), None);
    assert_eq!(s.status(t), Status::Waiting);
    assert_eq!(s.start(t), Some(t));
    assert_eq!(s.status(t), Status::Running);
}

#[test]
fn starting_a_blocked_thread_keeps_it_blocked() {
    let mut s = Scheduler::new();
    let t = spawn(&mut s, 0x10);
    block(&mut s, 5);
    s.pause(t);
    assert_eq!(s.start(t), None);
    assert_eq!(s.unblock_one(Q, Match::Value(5)), Some(t));
}

#[test]
fn pauses_nest() {
    let mut s = Scheduler::new();
    let t = s.create(0x10).unwrap();
    s.pause(t);
    assert_eq!(s.start(t), None);
    assert_eq!(s.start(t), Some(t));
    assert_eq!(s.start(t), None);
}

#[test]
fn irq_mode_defers_the_highest_priority_switch() {
    let mut s = Scheduler::new();
    let a = s.create(0x12).unwrap();
    let b = s.create(0x11).unwrap();
    let c = s.create(0x13).unwrap();
    for t in [a, b, c] {
        let next = s.start(t).unwrap();
        assert_eq!(s.switch_to(next, Mode::Irq), None);
    }
    assert_eq!(s.current(), ThreadId::MAIN);
    assert_eq!(s.take_deferred(), Some(b));
    assert_eq!(s.current(), b);
    assert_eq!(s.take_deferred(), None);
}

#[test]
fn pausing_the_deferred_thread_picks_another() {
    let mut s = Scheduler::new();
    let a = s.create(0x12).unwrap();
    let b = s.create(0x11).unwrap();
    for t in [a, b] {
        let next = s.start(t).unwrap();
        s.switch_to(next, Mode::Irq);
    }
    s.pause(b);
    assert_eq!(s.take_deferred(), Some(a));

    let mut s = Scheduler::new();
    let a = s.create(0x12).unwrap();
    let next = s.start(a).unwrap();
    s.switch_to(next, Mode::Irq);
    s.pause(a);
    assert_eq!(s.take_deferred(), None);
}

#[test]
fn restarting_the_current_thread_in_irq_mode_cancels_the_switch() {
    let mut s = Scheduler::new();
    let next = s.pause(ThreadId::MAIN).unwrap();
    assert_eq!(next, ThreadId::IDLE);
    s.switch_to(next, Mode::Irq);
    assert_eq!(s.start(ThreadId::MAIN), None);
    assert_eq!(s.take_deferred(), None);
    assert_eq!(s.current(), ThreadId::MAIN);
}

#[test]
fn exit_wakes_joiners_and_frees_the_slot() {
    let mut s = Scheduler::new();
    let t = spawn(&mut s, 0x20);
    assert_eq!(s.exit_code(t), None);
    assert!(!s.release(t));
    let next = s.block(JOIN, t.index() as u32);
    s.switch_to(next, Mode::Thread);
    assert_eq!(s.current(), t);
    assert_eq!(s.exit(-3, JOIN, t.index() as u32), ThreadId::MAIN);
    assert_eq!(s.exit_code(t), Some(-3));
    assert!(s.release(t));
    assert_eq!(s.status(t), Status::Uninitialized);
    assert_eq!(s.create(1), Some(t));
}

#[test]
fn slots_run_out() {
    let mut s = Scheduler::new();
    for _ in 2..MAX_THREADS {
        s.create(1).unwrap();
    }
    assert_eq!(s.create(1), None);
}

#[test]
fn lowering_the_own_priority_reschedules() {
    let mut s = Scheduler::new();
    let t = spawn(&mut s, 0x20);
    assert_eq!(s.set_prio(ThreadId::MAIN, 0x20), None);
    assert_eq!(s.set_prio(ThreadId::MAIN, 0x21), Some(t));
    assert_eq!(s.set_prio(t, 0x05), Some(t));
}

#[test]
fn mutex_owner_inherits_priority_until_unlock() {
    let mut s = Scheduler::new();
    let mut owner = None;
    assert_eq!(s.lock(&mut owner, M), None);
    let high = spawn(&mut s, 0x10);
    let next = s.lock(&mut owner, M);
    assert_eq!(next, Some(ThreadId::MAIN));
    run(&mut s, next);
    assert_eq!(s.prio(ThreadId::MAIN), 0x10);
    assert_eq!(s.base_prio(ThreadId::MAIN), MAIN_PRIO);
    let next = s.unlock(&mut owner, M).unwrap();
    assert_eq!(next, Some(high));
    assert_eq!(owner, Some(high));
    assert_eq!(s.prio(ThreadId::MAIN), MAIN_PRIO);
}

#[test]
fn inheritance_follows_the_chain_of_owners() {
    let mut s = Scheduler::new();
    let (mut m1, mut m2) = (None, None);
    s.lock(&mut m1, 1);
    let mid = spawn(&mut s, 0x18);
    s.lock(&mut m2, 2);
    let next = s.lock(&mut m1, 1);
    run(&mut s, next);
    let high = spawn(&mut s, 0x08);
    let next = s.lock(&mut m2, 2);
    assert_eq!(next, Some(ThreadId::MAIN));
    run(&mut s, next);
    assert_eq!((s.prio(mid), s.prio(ThreadId::MAIN)), (0x08, 0x08));
    let next = s.unlock(&mut m1, 1).unwrap();
    assert_eq!(next, Some(mid));
    run(&mut s, next);
    assert_eq!(s.unlock(&mut m2, 2), Ok(Some(high)));
    assert_eq!(s.prio(mid), 0x18);
}

#[test]
fn remaining_waiters_move_to_the_new_owner() {
    let mut s = Scheduler::new();
    let mut owner = None;
    s.lock(&mut owner, M);
    let mut waiters = [ThreadId::MAIN; 3];
    for (slot, prio) in waiters.iter_mut().zip([0x12, 0x11, 0x10]) {
        *slot = spawn(&mut s, prio);
        let next = s.lock(&mut owner, M);
        run(&mut s, next);
    }
    let next = s.unlock(&mut owner, M).unwrap();
    run(&mut s, next);
    for expected in [waiters[2], waiters[1], waiters[0]] {
        assert_eq!(owner, Some(expected));
        s.switch_to(expected, Mode::Thread);
        s.unlock(&mut owner, M).unwrap();
    }
    assert_eq!(owner, None);
}

#[test]
fn only_the_owner_can_unlock() {
    let mut s = Scheduler::new();
    let mut owner = None;
    assert_eq!(s.unlock(&mut owner, M), Err(NotOwner));
    s.lock(&mut owner, M);
    spawn(&mut s, 0x10);
    assert_eq!(s.unlock(&mut owner, M), Err(NotOwner));
    assert_eq!(s.wait_condvar(&mut owner, M, Q, 1), Err(NotOwner));
}

#[test]
fn condvar_wait_releases_the_mutex() {
    let mut s = Scheduler::new();
    let mut owner = None;
    let t = spawn(&mut s, 0x10);
    s.lock(&mut owner, M);
    let next = s.wait_condvar(&mut owner, M, Q, 0x44).unwrap();
    s.switch_to(next, Mode::Thread);
    assert_eq!((s.current(), owner), (ThreadId::MAIN, None));
    assert_eq!(s.unblock_one(Q, Match::Value(0x44)), Some(t));
}

#[test]
fn irq_wait_wakes_by_mask_and_reports_used_flags() {
    let mut s = Scheduler::new();
    let t = spawn(&mut s, 0x10);
    s.expect_irqs(0, 0b101);
    block(&mut s, 0b101);
    assert_eq!(s.irq_raised(0, 0b010, Q), 0);
    assert_eq!(s.irq_raised(1, 0b001, Q), 0);
    assert_eq!(s.irq_raised(0, 0b001, Q), 0b001);
    assert_eq!(s.take_deferred(), Some(t));
    assert_eq!(s.token(t), 0b001);
    assert_eq!(s.irq_raised(0, 0b001, Q), 0);
}

#[test]
fn irq_flags_are_consumed() {
    assert_eq!(check_irq_flags(0b111, 0b011, false), IrqCheck { flags: 0b100, ready: Some(0b011) });
    assert_eq!(check_irq_flags(0b111, 0b011, true), IrqCheck { flags: 0b100, ready: None });
    assert_eq!(check_irq_flags(0b100, 0b011, false), IrqCheck { flags: 0b100, ready: None });
}

/// Runs random operations and checks that the best runnable thread always has the CPU.
#[test]
fn random_operations_keep_the_highest_priority_thread_running() {
    let mut s = Scheduler::new();
    let mut owner = None;
    let mut seed = 0x1234_5678_u32;
    let mut random = |n: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed % n
    };
    for _ in 0..8 {
        spawn(&mut s, random(0x40) as u8);
    }
    for _ in 0..20_000 {
        let current = s.current();
        let next = match random(7) {
            0 if current != ThreadId::IDLE && owner != Some(current) => {
                Some(s.block(Q, 1 + random(3)))
            }
            1 | 2 => s.unblock_one(Q, Match::Value(1 + random(3))),
            3 => s.unblock_all(Q, Match::Mask(1 + random(3))),
            4 if current != ThreadId::IDLE && owner != Some(current) => s.lock(&mut owner, M),
            5 if owner == Some(current) => s.unlock(&mut owner, M).unwrap(),
            6 if current != ThreadId::IDLE => s.set_prio(current, random(0x40) as u8),
            _ => s.yield_now(),
        };
        run(&mut s, next);

        let mut last = 0;
        for t in s.list(s.first) {
            assert!(s.prio(t) >= last);
            last = s.prio(t);
        }
        assert_eq!(s.status(s.current()), Status::Running);
        assert_eq!(s.prio(s.current()), s.prio(s.first_runnable()));
    }
}

#[test]
fn finished_threads_keep_their_priority() {
    let mut s = Scheduler::new();
    let t = spawn(&mut s, 0x10);
    s.exit(3, JOIN, t.index() as u32);
    assert_eq!(s.status(t), Status::Finished);
    assert_eq!(s.set_prio(t, 0x08), None);
    assert_eq!(s.current(), ThreadId::MAIN);
    let next = s.yield_now();
    assert_eq!(next, None);
}
