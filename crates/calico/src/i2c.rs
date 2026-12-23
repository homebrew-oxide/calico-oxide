// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! I2C bus of the DSi, which connects the microcontroller for power and buttons.

use crate::sync::{Mutex, MutexGuard};
use calico_hw::{bios, regs::*};

pub use calico_abi::i2c::I2cDevice;

struct State {
    mcu_delay: i32,
}

#[doc(alias = "g_i2cMutex")]
static I2C: Mutex<State> = Mutex::new(State { mcu_delay: 0 });

/// The device did not answer after several attempts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NoAnswer;

const ATTEMPTS: usize = 8;

const STOP: u8 = 0xc5;

/// Exclusive use of the bus. Dropping it releases the bus.
#[doc(alias = "i2cUnlock")]
pub struct I2cBus {
    state: MutexGuard<'static, State>,
}

/// Waits until the bus is free and takes it.
#[doc(alias = "i2cLock")]
pub fn lock() -> I2cBus {
    I2cBus { state: I2C.lock() }
}

fn wait_busy() {
    while REG_I2C_CNT.read() & 0x80 != 0 {}
}

fn acknowledged() -> bool {
    wait_busy();
    REG_I2C_CNT.read() & 0x10 != 0
}

fn pause(delay: i32) {
    wait_busy();
    if delay > 0 {
        bios::wait_by_loop(delay);
    }
}

fn select_device(address: u8) -> bool {
    wait_busy();
    REG_I2C_DATA.write(address);
    REG_I2C_CNT.write(0xc2);
    acknowledged()
}

fn select_register(reg: u8, delay: i32) -> bool {
    pause(delay);
    REG_I2C_DATA.write(reg);
    REG_I2C_CNT.write(0xc0);
    acknowledged()
}

fn stop(read: bool, delay: i32) {
    let flags = u8::from(read) << 5;
    if delay != 0 {
        REG_I2C_CNT.write(flags | 0xc0);
        pause(delay);
        REG_I2C_CNT.write(STOP);
    } else {
        REG_I2C_CNT.write(flags | 0xc1);
    }
}

impl I2cBus {
    fn delay(&self, device: I2cDevice) -> i32 {
        match device {
            I2cDevice::MCU => self.state.mcu_delay,
        }
    }

    /// Sets the pause between bytes that the microcontroller needs.
    pub(crate) fn set_mcu_delay(&mut self, delay: i32) {
        self.state.mcu_delay = delay;
    }

    #[doc(alias = "i2cWriteRegister8")]
    pub fn write(&mut self, device: I2cDevice, reg: u8, data: u8) -> Result<(), NoAnswer> {
        let delay = self.delay(device);
        for _ in 0..ATTEMPTS {
            if select_device(device as u8) && select_register(reg, delay) {
                pause(delay);
                REG_I2C_DATA.write(data);
                stop(false, delay);
                if acknowledged() {
                    return Ok(());
                }
            }
            REG_I2C_CNT.write(STOP);
        }
        Err(NoAnswer)
    }

    #[doc(alias = "i2cReadRegister8")]
    pub fn read(&mut self, device: I2cDevice, reg: u8) -> Result<u8, NoAnswer> {
        let delay = self.delay(device);
        for _ in 0..ATTEMPTS {
            if select_device(device as u8) && select_register(reg, delay) {
                pause(delay);
                if select_device(device as u8 | 1) {
                    pause(delay);
                    stop(true, delay);
                    wait_busy();
                    return Ok(REG_I2C_DATA.read());
                }
            }
            REG_I2C_CNT.write(STOP);
        }
        Err(NoAnswer)
    }
}
