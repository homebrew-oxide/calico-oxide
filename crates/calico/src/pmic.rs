// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Power management chip.

use crate::spi::{SpiBaudrate, SpiBus, SpiDevice};
use calico_hw::cpu::IrqGuard;

pub use calico_abi::pmic::*;

fn begin(bus: &mut SpiBus, command: u8) {
    bus.start_hold(SpiDevice::PMIC, SpiBaudrate::Mhz1);
    bus.write(command);
    bus.end_hold(SpiDevice::PMIC, SpiBaudrate::Mhz1);
}

#[doc(alias = "pmicWriteRegister")]
pub fn write(bus: &mut SpiBus, reg: PmicRegister, data: u8) {
    begin(bus, reg as u8);
    bus.write(data);
}

#[doc(alias = "pmicReadRegister")]
pub fn read(bus: &mut SpiBus, reg: PmicRegister) -> u8 {
    begin(bus, reg as u8 | 1 << 7);
    bus.read()
}

/// Turns the console off.
#[doc(alias = "pmicIssueShutdown")]
pub fn shut_down() -> ! {
    let _guard = IrqGuard::new();
    let mut bus = crate::spi::lock();
    write(&mut bus, PmicRegister::Control, PMIC_CTRL_SHUTDOWN as u8);
    loop {
        core::hint::spin_loop();
    }
}
