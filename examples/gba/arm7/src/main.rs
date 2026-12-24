// SPDX-License-Identifier: ZPL-2.1
//! Checks the Game Boy Advance part of the library. Every result is a line in the log of mGBA, and
//! the screen turns green, or red if something is wrong. One check waits for the A button.

#![no_std]
#![no_main]
#![feature(thread_local)]

mod bios;
mod hardware;
mod kernel;
mod layout;

use calico::{IrqCell, mm::MM_PALRAM};
use core::fmt::{self, Write};

calico::entry!(main);

const BLUE: u16 = 0x7c00;
const GREEN: u16 = 0x03e0;
const RED: u16 = 0x001f;

/// Debug port of mGBA.
const DEBUG_STRING: usize = 0x04ff_f600;
const DEBUG_FLAGS: usize = 0x04ff_f700;
const DEBUG_ENABLE: usize = 0x04ff_f780;
const DEBUG_INFO: u16 = 3;

static FAILED: IrqCell<u32> = IrqCell::new(0);

struct Line {
    text: [u8; 255],
    len: usize,
}

impl Write for Line {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let n = s.len().min(self.text.len() - self.len);
        self.text[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        Ok(())
    }
}

fn log(args: fmt::Arguments) {
    let mut line = Line { text: [0; 255], len: 0 };
    let _ = line.write_fmt(args);
    // SAFETY: these are the registers of the debug port, which a console does not have.
    unsafe {
        (DEBUG_ENABLE as *mut u16).write_volatile(0xc0de);
        for (i, &byte) in line.text[..line.len].iter().chain(&[0]).enumerate() {
            ((DEBUG_STRING + i) as *mut u8).write_volatile(byte);
        }
        (DEBUG_FLAGS as *mut u16).write_volatile(DEBUG_INFO | 0x100);
    }
}

/// Reports one check, with the values that it saw.
fn check(name: &str, ok: bool, seen: fmt::Arguments) {
    if !ok {
        FAILED.with(|n| *n += 1);
    }
    log(format_args!("{name}: {} ({seen})", if ok { "ok" } else { "FAILED" }));
}

fn set_backdrop(color: u16) {
    // SAFETY: palette memory takes 16-bit writes, and nothing else uses its first color.
    unsafe { (MM_PALRAM as usize as *mut u16).write_volatile(color) };
}

fn main() {
    // SAFETY: the display control register. With no layers, the screen shows the first color.
    unsafe { (0x0400_0000 as *mut u16).write_volatile(0) };
    set_backdrop(BLUE);

    if layout::restarted() {
        check("restart", true, format_args!("returning from main starts again"));
        return finish();
    }

    layout::check_all();
    kernel::check_all();
    hardware::check_all();
    bios::check_all();
    hardware::check_keypad();

    // Returning from `main` resets the program, which then finds the mark.
    if FAILED.with(|n| *n) == 0 && layout::mark_restart() {
        return;
    }
    finish();
}

fn finish() {
    let failed = FAILED.with(|n| *n);
    set_backdrop(if failed == 0 { GREEN } else { RED });
    if failed == 0 {
        log(format_args!("gba: ok"));
    } else {
        log(format_args!("gba: {failed} checks failed"));
    }
    // The BIOS of mGBA leaves a program that was started again in user mode, where the scheduler
    // cannot work.
    loop {
        core::hint::spin_loop();
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    set_backdrop(RED);
    log(format_args!("gba: {info}"));
    loop {
        calico::bios::halt();
    }
}
