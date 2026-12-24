// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Wireless hardware of the DS, which the DSi has too.
//!
//! [`ntrwifi`](crate::ntrwifi) connects to access points with it.

use crate::{
    netbuf::{NetBuf, NetBufPool, NetBufQueue, PacketAllocator, PacketHeap},
    sync::{Mutex, MutexGuard},
    thread::{self, SpawnError, Stack, WaitQueue},
    tick::{self, TickTask, TooManyTasks, ticks_from_usec},
};
use calico_abi::irq::arm7::IRQ_WIFI;
use calico_hw::{cell::IrqCell, cpu::IrqGuard, irq, regs};
use calico_sched::Match;

pub use calico_dev::mwl::{Device as GenericDevice, *};

/// The hardware of this console.
#[derive(Clone, Copy, Debug)]
pub struct Hardware;

pub type Device = GenericDevice<Hardware>;

const THREAD_PRIO: u8 = 0x11;

const ON_TIMEOUT: tick::Callback = &|| handle_timer(&Hardware, Timer::Timeout);
const ON_DELAY: tick::Callback = &|| handle_timer(&Hardware, Timer::Delay);

static DEVICE: Mutex<Device> = Mutex::new(Device::new(Hardware, &()));
static IRQ_STATE: IrqCell<IrqState> = IrqCell::new(IrqState::new());
static TASKS: WaitQueue = WaitQueue::new();
static TIMERS: IrqCell<Option<[TickTask; 2]>> = IrqCell::new(None);
static STACK: Stack<0x700> = Stack::new();

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InitError {
    Thread(SpawnError),
    Timer(TooManyTasks),
}

impl core::fmt::Display for InitError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Thread(error) => core::fmt::Display::fmt(error, f),
            Self::Timer(error) => core::fmt::Display::fmt(error, f),
        }
    }
}

impl core::error::Error for InitError {}

/// Starts the thread that calls [`Callbacks`]. Does nothing if it already runs.
#[cold]
#[inline(never)]
pub fn init() -> Result<(), InitError> {
    let _device = DEVICE.lock();
    if TIMERS.with(|t| t.is_some()) {
        return Ok(());
    }
    let timer = |callback| {
        // Without a period, a timer only runs once per start.
        let task = TickTask::start(callback, 0, 0).map_err(InitError::Timer)?;
        task.stop();
        Ok(task)
    };
    let timers = {
        let _guard = IrqGuard::new();
        [timer(ON_TIMEOUT)?, timer(ON_DELAY)?]
    };
    thread::spawn(&STACK, THREAD_PRIO, run).map_err(InitError::Thread).map(drop)?;
    TIMERS.with(|t| *t = Some(timers));
    irq::set(IRQ_WIFI, || handle_irq(&Hardware));
    Ok(())
}

/// Gives access to the device. [`Callbacks`] already have it and must not call this.
pub fn device() -> MutexGuard<'static, Device> {
    DEVICE.lock()
}

fn run() -> i32 {
    loop {
        {
            let _guard = IrqGuard::new();
            while !IRQ_STATE.with(|s| s.has_tasks()) {
                TASKS.block(0);
            }
        }
        DEVICE.lock().run_task();
    }
}

impl PacketAllocator for Hardware {
    type Packet = NetBuf;

    fn alloc(&self, headroom: usize, len: usize, pool: NetBufPool) -> Option<NetBuf> {
        PacketHeap.alloc(headroom, len, pool)
    }
}

impl System for Hardware {
    type Queue = NetBufQueue;

    fn read(&self, reg: u16) -> u16 {
        regs::mwl(reg).read()
    }

    fn write(&self, reg: u16, value: u16) {
        regs::mwl(reg).write(value);
    }

    fn read_ram(&self, offset: u32) -> u16 {
        regs::mwl_ram(offset).read()
    }

    fn write_ram(&self, offset: u32, value: u16) {
        regs::mwl_ram(offset).write(value);
    }

    fn set_irq_enabled(&self, enabled: bool) {
        if enabled {
            irq::enable(IRQ_WIFI);
        } else {
            irq::disable(IRQ_WIFI);
        }
    }

    fn with_irq_state<R>(&self, f: impl FnOnce(&mut IrqState) -> R) -> R {
        IRQ_STATE.with(f)
    }

    fn wake(&self) {
        TASKS.unblock_one(Match::Value(0));
    }

    fn sleep_us(&self, us: u32) {
        thread::sleep_us(us);
    }

    fn start_timer(&self, timer: Timer, us: u32) {
        let callback = match timer {
            Timer::Timeout => ON_TIMEOUT,
            Timer::Delay => ON_DELAY,
        };
        TIMERS.with(|timers| {
            let timers = timers.as_ref().expect("the driver is not initialized");
            timers[timer as usize].restart(callback, ticks_from_usec(us), 0);
        });
    }

    fn stop_timer(&self, timer: Timer) {
        TIMERS.with(|timers| {
            if let Some(timers) = timers {
                timers[timer as usize].stop();
            }
        });
    }
}
