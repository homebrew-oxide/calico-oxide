// SPDX-License-Identifier: ZPL-2.1
//! Serves the buttons, the touch screen, the clock and power management for the ARM9.

#![no_std]
#![no_main]

use calico::{
    abi::{irq::IRQ_VBLANK, lcd::DISPSTAT_IE_VBLANK},
    debug::EmulatorOutput,
    env, irq, keypad, lcd, pm, rtc, thread, touch,
};
use core::fmt::Write;

calico::entry!(main);

fn main() {
    env::read_nvram_settings();
    keypad::start_ext_server().unwrap();
    lcd::set_irq_mask(DISPSTAT_IE_VBLANK, DISPSTAT_IE_VBLANK);
    irq::enable(IRQ_VBLANK);
    rtc::init();
    rtc::sync_time().unwrap();
    pm::init();
    touch::init();
    touch::start_server(80, thread::MAIN_PRIO).unwrap();
    let _ = writeln!(EmulatorOutput, "calico-oxide: hello from the ARM7");

    while pm::main_loop() {
        thread::wait_vblank();
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    let _ = writeln!(EmulatorOutput, "ARM7 {info}");
    loop {
        calico::bios::halt();
    }
}
