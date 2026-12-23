// SPDX-License-Identifier: ZPL-2.1
//! Fills the main screen with a color.

#![no_std]
#![no_main]

use calico::{debug::EmulatorOutput, mm::MM_PALRAM, pm, regs::REG_DISPCNT_A, thread};
use core::fmt::Write;

calico::entry!(main);

/// Shows the backdrop color of an engine without any layers.
const DISPCNT_GRAPHICS: u32 = 1 << 16;

fn main() {
    REG_DISPCNT_A.write(DISPCNT_GRAPHICS);
    // SAFETY: palette memory is there while the engine has power, and nothing else uses it.
    unsafe { (MM_PALRAM as usize as *mut u16).write_volatile(0x7c1f) };
    let _ = writeln!(EmulatorOutput, "calico-oxide: hello from the ARM9");

    while pm::main_loop() {
        thread::wait_vblank();
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    let _ = writeln!(EmulatorOutput, "ARM9 {info}");
    loop {
        calico::cp15::wait_for_irq();
    }
}
