// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! General purpose pins.

use crate::thread;
use calico_hw::regs::REG_GPIO_WL;

pub use calico_abi::gpio::*;

/// Connects one of the two wireless modules of the DSi.
#[doc(alias = "gpioSetWlModule")]
pub fn select_wireless(module: GpioWlModule) {
    let old = REG_GPIO_WL.read();
    let new = match module {
        GpioWlModule::Atheros => old & !(GPIO_WL_MITSUMI as u16),
        GpioWlModule::Mitsumi => old | GPIO_WL_MITSUMI as u16,
    };
    if new == old {
        return;
    }
    REG_GPIO_WL.write(new);
    if module == GpioWlModule::Mitsumi {
        thread::sleep_us(5000);
    }
}
