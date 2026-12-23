// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Microcontroller of the DSi, which watches the buttons and the battery.

use crate::{
    i2c::{self, I2cDevice, NoAnswer},
    pmic,
    thread::{self, SpawnError, Stack},
};
use calico_abi::irq::arm7::IRQ2_MCU;
use calico_hw::{cell::IrqCell, cpu::IrqGuard, irq};

pub use calico_abi::mcu::*;

/// Receives the `MCU_IRQ_*` bit of an event, in a thread.
#[doc(alias = "McuIrqHandler")]
pub type Handler = fn(u32);

struct State {
    power_button: McuPwrBtnState,
    handlers: [Option<Handler>; 8],
}

static STATE: IrqCell<State> =
    IrqCell::new(State { power_button: McuPwrBtnState::Normal, handlers: [None; 8] });

static STACK: Stack<0x400> = Stack::new();

const ALL_EVENTS: u32 = MCU_IRQ_PWRBTN_RESET
    | MCU_IRQ_PWRBTN_SHUTDOWN
    | MCU_IRQ_PWRBTN_BEGIN
    | MCU_IRQ_BATTERY_EMPTY
    | MCU_IRQ_BATTERY_LOW
    | MCU_IRQ_VOLBTN;

pub fn read(reg: McuRegister) -> Result<u8, NoAnswer> {
    i2c::lock().read(I2cDevice::MCU, reg as u8)
}

pub fn write(reg: McuRegister, data: u8) -> Result<(), NoAnswer> {
    i2c::lock().write(I2cDevice::MCU, reg as u8, data)
}

/// Sets the bus up for the firmware version of the controller.
#[doc(alias = "mcuInit")]
pub fn init() {
    let mut bus = i2c::lock();
    // Like a version that is too new, no answer gives the shorter pause.
    let version = bus.read(I2cDevice::MCU, McuRegister::Version as u8).unwrap_or(0xff);
    bus.set_mcu_delay(if version <= 0x20 { 0x180 } else { 0x90 });
}

fn serve_events() -> i32 {
    irq::second::enable(IRQ2_MCU);
    loop {
        let flags = u32::from(read(McuRegister::IrqFlags).unwrap_or(0xff));
        let button = if flags & MCU_IRQ_PWRBTN_SHUTDOWN != 0 {
            Some(McuPwrBtnState::Shutdown)
        } else if flags & MCU_IRQ_PWRBTN_RESET != 0 {
            Some(McuPwrBtnState::Reset)
        } else if flags & MCU_IRQ_PWRBTN_BEGIN != 0 {
            Some(McuPwrBtnState::Begin)
        } else {
            None
        };
        let handlers = STATE.with(|s| {
            s.power_button = button.unwrap_or(s.power_button);
            s.handlers
        });
        for (bit, handler) in handlers.iter().enumerate() {
            if let Some(handler) = handler.filter(|_| flags & 1 << bit != 0) {
                handler(1 << bit);
            }
        }
        thread::wait_irq2(false, IRQ2_MCU);
    }
}

/// Starts the thread that calls the handlers.
#[doc(alias = "mcuStartThread")]
pub fn start(prio: u8) -> Result<(), SpawnError> {
    thread::spawn(&STACK, prio, serve_events).map(drop)
}

/// Sets the handler of the events in `mask`.
#[doc(alias = "mcuIrqSet")]
pub fn set_handler(mask: u32, handler: Option<Handler>) {
    STATE.with(|s| {
        for (bit, slot) in s.handlers.iter_mut().enumerate() {
            if mask & ALL_EVENTS & 1 << bit != 0 {
                *slot = handler;
            }
        }
    });
}

#[doc(alias("mcuGetPwrBtnState", "g_mcuPwrBtnState"))]
pub fn power_button() -> McuPwrBtnState {
    STATE.with(|s| s.power_button)
}

/// Restarts the console.
#[doc(alias = "mcuIssueReset")]
pub fn reset() -> ! {
    let _guard = IrqGuard::new();
    let mut bus = i2c::lock();
    // There is nothing left to do if the controller does not answer.
    let _ = bus.write(I2cDevice::MCU, McuRegister::WarmbootFlag as u8, 1);
    let _ = bus.write(I2cDevice::MCU, McuRegister::DoReset as u8, 1);
    loop {
        core::hint::spin_loop();
    }
}

/// Turns the console off.
#[doc(alias = "mcuIssueShutdown")]
pub fn shut_down() -> ! {
    let _guard = IrqGuard::new();
    // The power chip still works if the controller does not answer.
    let _ = i2c::lock().write(I2cDevice::MCU, McuRegister::DoReset as u8, 2);
    pmic::shut_down()
}
