// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Work in interrupt mode, which only leaves tasks for the thread.

use super::{MwlMode, MwlStatus, System, regs::*};

/// Work for the thread. The first ones are the most urgent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Task {
    TxEnd,
    RxEnd,
    BeaconLost,
    RxMgmt,
    Mlme,
    RxData,
}

impl Task {
    const ALL: [Self; 6] =
        [Self::TxEnd, Self::RxEnd, Self::BeaconLost, Self::RxMgmt, Self::Mlme, Self::RxData];
}

/// Progress of the current operation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum MlmeState {
    Idle,
    Preparing,
    ScanSetup,
    ScanBusy,
    JoinBusy,
    JoinDone,
    AuthBusy,
    AuthDone,
    AssocBusy,
    AssocDone,
    StateLost,
}

/// Timers of the driver.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Timer {
    Timeout,
    Delay,
}

/// What the interrupt handlers share with the driver.
#[derive(Debug)]
pub struct IrqState {
    tasks: u8,
    pub(super) mode: MwlMode,
    pub(super) status: MwlStatus,
    pub(super) mlme: MlmeState,
    /// State to enter when a timer expires.
    pub(super) timer_targets: [MlmeState; 2],
    pub(super) has_beacon_sync: bool,
    pub(super) beacon_loss_count: u16,
    /// 0 turns the check off.
    pub(super) beacon_loss_threshold: u16,
    /// End of the received frames, in halfwords.
    pub(super) rx_write_cursor: u16,
}

impl IrqState {
    pub const fn new() -> Self {
        Self {
            tasks: 0,
            mode: MwlMode::Test,
            status: MwlStatus::Idle,
            mlme: MlmeState::Idle,
            timer_targets: [MlmeState::Idle; 2],
            has_beacon_sync: false,
            beacon_loss_count: 0,
            beacon_loss_threshold: 0,
            rx_write_cursor: 0,
        }
    }

    pub fn has_tasks(&self) -> bool {
        self.tasks != 0
    }

    pub(super) fn reset(&mut self) {
        *self = Self { mode: self.mode, ..Self::new() };
    }

    /// Returns whether the task is a new one.
    pub(super) fn push_task(&mut self, task: Task) -> bool {
        let old = self.tasks;
        self.tasks |= 1 << task as u8;
        self.tasks != old
    }

    pub(super) fn pop_task(&mut self) -> Option<Task> {
        let index = self.tasks.trailing_zeros();
        self.tasks &= self.tasks.wrapping_sub(1);
        Task::ALL.get(index as usize).copied()
    }

    /// Returns whether the state changed. Only one operation can start at a time.
    pub(super) fn set_mlme(&mut self, state: MlmeState) -> bool {
        let ok = state != MlmeState::Preparing || self.mlme == MlmeState::Idle;
        if ok {
            self.mlme = state;
        }
        if ok && !matches!(state, MlmeState::Idle | MlmeState::Preparing) {
            self.push_task(Task::Mlme);
        }
        ok
    }

    /// Counts a beacon that should arrive now. Receiving one resets the counter.
    fn expect_beacon(&mut self) {
        if self.status != MwlStatus::Class3 || self.beacon_loss_threshold == 0 {
            return;
        }
        self.beacon_loss_count += 1;
        if self.beacon_loss_count > self.beacon_loss_threshold {
            self.has_beacon_sync = false;
            self.beacon_loss_count = 0;
            self.beacon_loss_threshold = 0;
            self.push_task(Task::BeaconLost);
        }
    }
}

impl Default for IrqState {
    fn default() -> Self {
        Self::new()
    }
}

/// Handles the interrupt of the wireless hardware.
pub fn handle_irq<S: System>(system: &S) {
    loop {
        let irqs = system.read(W_IE) & system.read(W_IF);
        if irqs == 0 {
            break;
        }
        system.write(W_IF, irqs);

        let is_beacon_due = system.with_irq_state(|s| {
            if irqs & W_IRQ_PRE_TBTT != 0 {
                s.expect_beacon();
            }
            if irqs & W_IRQ_RX_END != 0 {
                s.rx_write_cursor = system.read(W_RXBUF_WRCSR);
                s.push_task(Task::RxEnd);
            }
            if irqs & W_IRQ_TX_END != 0 {
                s.push_task(Task::TxEnd);
            }
            irqs & W_IRQ_TBTT != 0 && s.mode >= MwlMode::LocalGuest
        });
        if is_beacon_due {
            system.write(W_POWER_TX, system.read(W_POWER_TX) | 1);
            // The hardware turns the TX queues off at this time.
            system.write(W_TXREQ_SET, 0xd);
        }
        system.wake();
    }
}

/// Handles the end of a timer.
pub fn handle_timer<S: System>(system: &S, timer: Timer) {
    system.with_irq_state(|s| s.set_mlme(s.timer_targets[timer as usize]));
    system.wake();
}
