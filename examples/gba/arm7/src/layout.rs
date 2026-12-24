// SPDX-License-Identifier: ZPL-2.1
//! Where the linker script and the startup code put things.

use crate::check;
use calico::{IrqCell, hw::start, mm::*};
use core::{hint::black_box, mem::MaybeUninit};

const MULTIBOOT: bool = cfg!(feature = "multiboot");
const IMAGE: u32 = if MULTIBOOT { MM_EWRAM } else { MM_CARTROM0 };

static DATA: IrqCell<[u32; 4]> = IrqCell::new([11, 22, 33, 44]);
static BSS: IrqCell<[u32; 64]> = IrqCell::new([0; 64]);
static RODATA: [u32; 4] = [5, 6, 7, 8];
#[unsafe(link_section = ".ewram.words")]
static EWRAM_DATA: IrqCell<[u32; 4]> = IrqCell::new([55, 66, 77, 88]);
#[unsafe(link_section = ".sbss.words")]
static EWRAM_BSS: IrqCell<[u32; 64]> = IrqCell::new([0; 64]);

static CONSTRUCTED: IrqCell<u32> = IrqCell::new(0);

unsafe extern "C" fn construct() {
    CONSTRUCTED.with(|n| *n += 1);
}

#[used]
#[unsafe(link_section = ".init_array")]
static CONSTRUCTOR: unsafe extern "C" fn() = construct;

#[unsafe(link_section = ".iwram.sum")]
#[instruction_set(arm::a32)]
#[inline(never)]
fn sum_in_iwram(words: &[u32]) -> (u32, u32) {
    let pc: u32;
    // SAFETY: only reads the program counter.
    unsafe { core::arch::asm!("mov {}, pc", out(reg) pc, options(nomem, nostack)) };
    (words.iter().sum(), pc)
}

fn within(addr: u32, start: u32, size: u32) -> bool {
    (start..start + size).contains(&addr)
}

fn addr<T: ?Sized>(value: &T) -> u32 {
    core::ptr::from_ref(value).cast::<u8>() as usize as u32
}

fn stack_address() -> u32 {
    let local = 0u32;
    addr(black_box(&local))
}

fn byte(at: u32) -> u8 {
    // SAFETY: only called with addresses of the header.
    unsafe { (at as usize as *const u8).read_volatile() }
}

pub fn check_all() {
    let code = check_all as fn() as usize as u32;
    let rodata = addr(&RODATA);
    check(
        "image",
        within(code, IMAGE, 0x4_0000) && within(rodata, IMAGE, 0x4_0000),
        format_args!("code {code:#010x}, constants {rodata:#010x}"),
    );
    let (fixed, version) = (byte(IMAGE + 0xb2), byte(IMAGE + 0xbd));
    let mode = (start::boot_mode(), start::multiboot_slave_id());
    check(
        "header",
        fixed == 0x96 && version == 0xf0 && (MULTIBOOT || mode == (0, 0)),
        format_args!("{fixed:#x} {version:#x}, boot mode {} of console {}", mode.0, mode.1),
    );

    let (data, data_at) = (DATA.with(|d| *d), addr(&DATA));
    check(
        "data",
        data == [11, 22, 33, 44] && within(data_at, MM_IWRAM, 0x7c00),
        format_args!("{data:?} at {data_at:#010x}"),
    );
    let (zero, bss_at) = (BSS.with(|d| d.iter().all(|&w| w == 0)), addr(&BSS));
    check(
        "bss",
        zero && within(bss_at, MM_IWRAM, 0x7c00),
        format_args!("zero {zero} at {bss_at:#010x}"),
    );
    let (data, data_at) = (EWRAM_DATA.with(|d| *d), addr(&EWRAM_DATA));
    check(
        "ewram data",
        data == [55, 66, 77, 88] && within(data_at, MM_EWRAM, MM_EWRAM_SZ),
        format_args!("{data:?} at {data_at:#010x}"),
    );
    let (zero, bss_at) = (EWRAM_BSS.with(|d| d.iter().all(|&w| w == 0)), addr(&EWRAM_BSS));
    check(
        "ewram bss",
        zero && within(bss_at, MM_EWRAM, MM_EWRAM_SZ),
        format_args!("zero {zero} at {bss_at:#010x}"),
    );
    let constructed = CONSTRUCTED.with(|n| *n);
    check("constructors", constructed == 1, format_args!("ran {constructed} times"));

    let (sum, pc) = sum_in_iwram(black_box(&RODATA));
    check(
        "iwram code",
        sum == 26 && within(pc, MM_IWRAM, 0x7c00),
        format_args!("sum {sum} at {pc:#010x}"),
    );
    let sp = stack_address();
    check("main stack", within(sp, MM_IWRAM + 0x6000, 0x1c00), format_args!("{sp:#010x}"));

    let heap = start::take_heap().map(|heap| {
        let range = (addr(heap), heap.len() as u32);
        heap.fill(MaybeUninit::new(0xa5));
        range
    });
    let (at, len) = heap.unwrap_or_default();
    check(
        "heap",
        within(at, MM_EWRAM, MM_EWRAM_SZ)
            && at + len == MM_EWRAM + MM_EWRAM_SZ
            && len > 0x2_0000
            && start::take_heap().is_none(),
        format_args!("{len:#x} bytes at {at:#010x}, handed out once"),
    );
}

/// Mark in the memory of the cartridge, which the reset keeps.
const MARK: &[u8; 4] = b"back";

fn sram(i: usize) -> *mut u8 {
    (MM_CARTRAM as usize + i) as *mut u8
}

/// Writes the mark. Returns `false` for multiboot programs, which have no such memory.
pub fn mark_restart() -> bool {
    for (i, &b) in MARK.iter().enumerate() {
        // SAFETY: the memory of the cartridge takes single bytes, and only this uses it.
        unsafe { sram(i).write_volatile(if MULTIBOOT { 0 } else { b }) };
    }
    !MULTIBOOT
}

/// Takes the mark away and says whether it was there.
pub fn restarted() -> bool {
    let mut there = !MULTIBOOT;
    for (i, &b) in MARK.iter().enumerate() {
        // SAFETY: as in `mark_restart`.
        unsafe {
            there &= sram(i).read_volatile() == b;
            sram(i).write_volatile(0);
        }
    }
    there
}
