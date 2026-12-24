// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! I2C bus of the DSi, which connects the microcontroller for power and buttons.

use crate::{
    dsi_only::i2c as imp,
    sync::{Mutex, MutexGuard},
};

pub use calico_abi::i2c::I2cDevice;

struct State {
    mcu_delay: i32,
}

#[doc(alias = "g_i2cMutex")]
static I2C: Mutex<State> = Mutex::new(State { mcu_delay: 0 });

/// The device did not answer after several attempts. In DS mode, none does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NoAnswer;

impl core::fmt::Display for NoAnswer {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("no answer on the I2C bus")
    }
}

impl core::error::Error for NoAnswer {}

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

impl I2cBus {
    fn delay(&self, device: I2cDevice) -> i32 {
        match device {
            I2cDevice::MCU => self.state.mcu_delay,
            _ => 0,
        }
    }

    /// Sets the pause between bytes that the microcontroller needs.
    pub(crate) fn set_mcu_delay(&mut self, delay: i32) {
        self.state.mcu_delay = delay;
    }

    #[doc(alias = "i2cWriteRegister8")]
    pub fn write(&mut self, device: I2cDevice, reg: u8, data: u8) -> Result<(), NoAnswer> {
        write(self.delay(device), device, reg, data)
    }

    #[doc(alias = "i2cReadRegister8")]
    pub fn read(&mut self, device: I2cDevice, reg: u8) -> Result<u8, NoAnswer> {
        read(self.delay(device), device, reg)
    }
}

dsi_gates! {
    fn write(delay: i32, device: I2cDevice, reg: u8, data: u8) -> Result<(), NoAnswer> {
        imp::write(delay, device, reg, data)
    } else { Err(NoAnswer) }

    fn read(delay: i32, device: I2cDevice, reg: u8) -> Result<u8, NoAnswer> {
        imp::read(delay, device, reg)
    } else { Err(NoAnswer) }
}
