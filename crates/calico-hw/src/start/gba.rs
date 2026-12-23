// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

use super::*;
use calico_abi::{gba::io::*, gba::mm::*};
use core::arch::global_asm;

// Programs are built for a cartridge or for the multiboot protocol. The linker script picks the
// sections of one of them.
global_asm!(
    ".macro calico_gba_start kind, suffix, is_mb",
    ".section .romhdr.\\kind, \"ax\", %progbits",
    ".arm",
    ".balign 4",
    ".global __gba_rom_header\\suffix",
    "__gba_rom_header\\suffix:",
    "b __gba_start\\suffix",
    // Tools fill in the logo and the title.
    ".fill 156, 1, 0",
    ".fill 16, 1, 0",
    ".ascii \"01\"",
    ".byte 0x96, 0, 0",
    ".fill 7, 1, 0",
    // Version and checksum.
    ".byte 0, 0xf0",
    ".hword 0",
    ".if \\is_mb",
    "b __gba_start\\suffix",
    ".else",
    "b .",
    ".endif",
    // Boot mode and slave number, which the BIOS writes.
    ".byte 0, 0",
    ".fill 10, 1, 0",
    ".section .crt0.\\kind, \"ax\", %progbits",
    ".arm",
    ".balign 4",
    ".global __gba_start\\suffix",
    ".type __gba_start\\suffix, %function",
    "__gba_start\\suffix:",
    "msr cpsr_c, #{masked} | {svc}",
    "mov r11, #{io}",
    "strb r11, [r11, #{ime}]",
    ".if \\is_mb",
    // Flash cartridges start the program from ROM, so it moves itself to EWRAM.
    "mov r12, #{rom} >> 24",
    "cmp r12, pc, lsr #24",
    "bne 2f",
    "mov r0, #{rom}",
    "mov r1, #{ewram}",
    "mov r2, #{ewram_size}",
    "1: subs r2, r2, #8 * 4",
    "ldm r0!, {{r3-r10}}",
    "stm r1!, {{r3-r10}}",
    "bgt 1b",
    "adr r0, 2f",
    "eor r0, r0, #{rom} ^ {ewram}",
    "bx r0",
    "2:",
    ".endif",
    "ldr sp, =__sp_svc",
    "msr cpsr_c, #{masked} | {irq}",
    "ldr sp, =__sp_irq",
    // The BIOS call clears most of IWRAM, but not its last 512 bytes.
    "msr cpsr_c, #{sys}",
    "ldr sp, ={iwram_end} - 0x100",
    ".if \\is_mb",
    "mov r0, #0xfe",
    ".else",
    "mov r0, #0xff",
    ".endif",
    "swi 0x01 << 16",
    "ldr sp, =__sp_usr",
    ".if \\is_mb == 0",
    "ldr r12, =0x4317",
    "str r12, [r11, #{waitcnt}]",
    ".endif",
    "ldr r0, =__iwram_lma",
    "ldr r1, =__iwram_start",
    "ldr r2, =__iwram_end",
    "bl 3f",
    "ldr r12, =__irq_vector",
    "ldr r1, =__calico_irq_entry",
    "str r1, [r12]",
    ".if \\is_mb",
    "mov r0, #0",
    "ldr r1, =__ewram_bss_start",
    "ldr r2, =__ewram_bss_end",
    "1: cmp r1, r2",
    "strlo r0, [r1], #4",
    "blo 1b",
    ".else",
    "ldr r0, =__ewram_lma",
    "ldr r1, =__ewram_start",
    "ldr r2, =__ewram_end",
    "bl 3f",
    ".endif",
    "ldr r12, ={start}",
    "bx r12",
    "3: cmp r1, r2",
    "ldrlo r3, [r0], #4",
    "strlo r3, [r1], #4",
    "blo 3b",
    "bx lr",
    ".pool",
    ".endm",
    "calico_gba_start cart, , 0",
    "calico_gba_start mb, _mb, 1",
    ".purgem calico_gba_start",
    masked = const MASKED,
    svc = const ARM_PSR_MODE_SVC,
    irq = const ARM_PSR_MODE_IRQ,
    sys = const ARM_PSR_MODE_SYS,
    io = const MM_IO,
    ime = const IO_IME,
    waitcnt = const IO_WAITCNT,
    rom = const MM_CARTROM0,
    ewram = const MM_EWRAM,
    ewram_size = const MM_EWRAM_SZ,
    iwram_end = const MM_IWRAM + MM_IWRAM_SZ,
    start = sym start_gba,
);

unsafe extern "C" {
    static __heap_start: [u8; 0];
    static __heap_end: [u8; 0];
    static __gba_boot_mode: u8;
    static __gba_mb_slave_id: u8;
}

unsafe extern "C" fn start_gba() -> ! {
    let addr = |symbol: *const [u8; 0]| symbol as usize as u32;
    // SAFETY: this is the startup code, and it runs once.
    unsafe {
        start(false, (addr(&raw const __heap_start), addr(&raw const __heap_end)));
        run_constructors();
        __calico_main()
    }
}

/// How the BIOS started a multiboot program, or 0.
#[doc(alias = "__gba_boot_mode")]
pub fn boot_mode() -> u8 {
    // SAFETY: the byte is part of the header, and only the BIOS writes it.
    unsafe { (&raw const __gba_boot_mode).read_volatile() }
}

/// Number of this console among those that received a multiboot program.
#[doc(alias = "__gba_mb_slave_id")]
pub fn multiboot_slave_id() -> u8 {
    // SAFETY: as for `boot_mode`.
    unsafe { (&raw const __gba_mb_slave_id).read_volatile() }
}
