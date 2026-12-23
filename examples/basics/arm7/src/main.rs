// SPDX-License-Identifier: ZPL-2.1
//! Answers the messages of the ARM9 and passes X and Y on.

#![no_std]
#![no_main]

use calico::{
    abi::{irq::IRQ_VBLANK, lcd::DISPSTAT_IE_VBLANK},
    debug::EmulatorOutput,
    irq, keypad, lcd, pm,
    pxi::{self, Channel},
    sync::Mailbox,
    thread::{self, MAIN_PRIO, Stack},
};
use core::fmt::Write;

calico::entry!(main);

static SERVER_STACK: Stack<1024> = Stack::new();
static REQUESTS: Mailbox<8> = Mailbox::new();

fn serve() -> i32 {
    loop {
        let first = REQUESTS.recv();
        // The top 6 bits have the number of words that follow.
        let sum = (0..first >> 26).fold(first << 6 >> 6, |sum, _| sum + REQUESTS.recv());
        pxi::reply(Channel::User0, sum + 1);
    }
}

fn main() {
    keypad::start_ext_server().unwrap();
    lcd::set_irq_mask(DISPSTAT_IE_VBLANK, DISPSTAT_IE_VBLANK);
    irq::enable(IRQ_VBLANK);
    pm::init();
    let _server = thread::spawn(&SERVER_STACK, MAIN_PRIO - 1, serve).unwrap();
    pxi::set_mailbox(Channel::User0, &REQUESTS);
    let _ = writeln!(EmulatorOutput, "basics: the ARM7 answers messages");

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
