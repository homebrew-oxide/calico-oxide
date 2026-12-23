// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

use crate::i2c::NoAnswer;
use calico_abi::i2c::I2cDevice;
use calico_hw::{bios, regs::*};

const ATTEMPTS: usize = 8;

const STOP: u8 = 0xc5;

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

pub fn write(delay: i32, device: I2cDevice, reg: u8, data: u8) -> Result<(), NoAnswer> {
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

pub fn read(delay: i32, device: I2cDevice, reg: u8) -> Result<u8, NoAnswer> {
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
