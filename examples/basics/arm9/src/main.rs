// SPDX-License-Identifier: ZPL-2.1
//! Checks threads, ticks, interrupts, messages and buttons. Every result is a line on the debug
//! port of an emulator, and the main screen turns green, or red if something is wrong.

#![no_std]
#![no_main]

use calico::{
    IrqCell,
    debug::EmulatorOutput,
    keypad::{self, Keypad},
    mm::MM_PALRAM,
    pm,
    pxi::{self, Channel},
    regs::REG_DISPCNT_A,
    sync::Mailbox,
    thread::{self, MAIN_PRIO, Stack},
    tick::{self, TickTask, ticks_from_usec},
};
use core::{fmt::Write, hint::black_box};

calico::entry!(main);

/// Shows the backdrop color of an engine without any layers.
const DISPCNT_GRAPHICS: u32 = 1 << 16;
const BLUE: u16 = 0x7c00;
const GREEN: u16 = 0x03e0;
const RED: u16 = 0x001f;

const TURNS: usize = 4;

static WORKER_STACK: Stack<2048> = Stack::new();
static TO_WORKER: Mailbox<1> = Mailbox::new();
static TO_MAIN: Mailbox<1> = Mailbox::new();
static ORDER: IrqCell<([u8; TURNS * 2], usize)> = IrqCell::new(([b'-'; TURNS * 2], 0));
static MILLISECONDS: IrqCell<u32> = IrqCell::new(0);

fn set_backdrop(color: u16) {
    // SAFETY: palette memory is there while the engine has power, and nothing else uses it.
    unsafe { (MM_PALRAM as usize as *mut u16).write_volatile(color) };
}

fn record(name: u8) {
    ORDER.with(|(names, len)| {
        names[*len] = name;
        *len += 1;
    });
}

/// The main thread and a worker pass a number back and forth.
fn check_threads() -> bool {
    let worker = thread::spawn(&WORKER_STACK, MAIN_PRIO, || {
        for _ in 0..TURNS {
            let number = TO_WORKER.recv();
            record(b'w');
            TO_MAIN.try_send(number + 1);
        }
        7
    })
    .unwrap();
    let mut number = 0;
    for _ in 0..TURNS {
        record(b'm');
        TO_WORKER.try_send(number);
        number = TO_MAIN.recv();
    }
    let code = worker.join();
    let order = ORDER.with(|(names, _)| *names);
    let order = str::from_utf8(&order).unwrap();
    let _ = writeln!(EmulatorOutput, "threads: order {order}, number {number}, exit code {code}");
    order == "mwmwmwmw" && number == TURNS as u32 && code == 7
}

/// The task of `main` counts milliseconds while this thread sleeps.
fn check_ticks() -> bool {
    let (start, before) = (tick::count(), MILLISECONDS.with(|n| *n));
    thread::sleep_us(50_000);
    let elapsed = tick::count() - start;
    let calls = MILLISECONDS.with(|n| *n) - before;
    let expected = u64::from(ticks_from_usec(50_000));
    let _ = writeln!(EmulatorOutput, "ticks: slept {elapsed} of {expected}, {calls} calls");
    (expected..expected + expected / 50).contains(&elapsed) && (49..=51).contains(&calls)
}

#[inline(never)]
fn checksum(seed: u32) -> u32 {
    let mut words = [seed; 16];
    for i in 1..words.len() {
        words[i] = black_box(words[i - 1]).wrapping_mul(0x0019_660d).wrapping_add(0x3c6e_f35f);
    }
    black_box(&words).iter().fold(0, |sum, word| sum ^ word)
}

/// Interrupts must not change the registers or the stack of a thread that is running.
fn check_interrupts() -> bool {
    let expected = checksum(1);
    let start = MILLISECONDS.with(|n| *n);
    let (mut rounds, mut wrong) = (0u32, 0u32);
    let mut calls = 0;
    while calls < 50 {
        wrong += u32::from(checksum(1) != expected);
        rounds += 1;
        calls = MILLISECONDS.with(|n| *n) - start;
    }
    let _ = writeln!(
        EmulatorOutput,
        "interrupts: {calls} during {rounds} rounds of work, {wrong} wrong results"
    );
    wrong == 0
}

/// The ARM7 answers with the sum of everything it gets, plus 1.
fn check_messages() -> bool {
    pxi::wait_remote(Channel::User0);
    let short = pxi::send_and_receive(Channel::User0, 1000);
    let long = pxi::send_with_data_and_receive(Channel::User0, 1, &[20, 300, 4000]);
    let _ = writeln!(EmulatorOutput, "messages: the ARM7 answered {short} and {long}");
    short == 1001 && long == 4322
}

fn main() {
    set_backdrop(BLUE);
    REG_DISPCNT_A.write(DISPCNT_GRAPHICS);

    let period = ticks_from_usec(1000);
    let counter = TickTask::start(&|| MILLISECONDS.with(|n| *n += 1), period, period).unwrap();
    // Every check runs, also after one that failed.
    let ok = check_threads() & check_ticks() & check_interrupts() & check_messages();
    drop(counter);
    set_backdrop(if ok { GREEN } else { RED });
    let _ = writeln!(EmulatorOutput, "basics: {}", if ok { "ok" } else { "failed" });

    let mut keys = Keypad::new();
    while pm::main_loop() {
        thread::wait_vblank();
        keypad::read(&mut keys);
        if keys.down() | keys.up() != 0 {
            let (down, up) = (keys.down(), keys.up());
            let _ = writeln!(EmulatorOutput, "keys: {down:#05x} pressed, {up:#05x} released");
        }
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    let _ = writeln!(EmulatorOutput, "ARM9 {info}");
    set_backdrop(RED);
    loop {
        calico::cp15::wait_for_irq();
    }
}
