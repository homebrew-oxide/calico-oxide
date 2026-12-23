// SPDX-License-Identifier: ZPL-2.1
//! Starts everything that the ARM7 can do for the ARM9.

#![no_std]
#![no_main]

use calico::{
    abi::{irq::IRQ_VBLANK, lcd::DISPSTAT_IE_VBLANK},
    blk,
    debug::EmulatorOutput,
    env, irq, keypad, lcd, mic, pm, rtc, sound,
    thread::{self, MAIN_PRIO},
    touch, wlmgr,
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
    blk::init();
    touch::init();
    touch::start_server(80, MAIN_PRIO).unwrap();
    sound::start_server(MAIN_PRIO - 0x10).unwrap();
    mic::start_server(MAIN_PRIO - 0x18).unwrap();
    wlmgr::start_server(MAIN_PRIO - 8).unwrap();
    let _ = writeln!(EmulatorOutput, "servers: the ARM7 runs all servers");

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
