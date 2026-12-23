// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

use super::*;
use crate::regs::REG_EXMEMCNT;
use calico_abi::{
    cp15::*,
    io::*,
    mm::{arm9::*, *},
    mm_env::*,
    system::*,
};
use core::arch::global_asm;

const CR_BOOT: u32 = CP15_CR_SB1 | CP15_CR_ALT_VECTORS;
const CR_RUN: u32 =
    CP15_CR_PU_ENABLE | CP15_CR_DCACHE_ENABLE | CP15_CR_ICACHE_ENABLE | CP15_CR_ROUND_ROBIN;

global_asm!(
    ".section .vectors, \"ax\", %progbits",
    ".arm",
    "b .Lvec_rst",
    "b .Lvec_und",
    "b .Lvec_svc",
    "b .Lvec_pabt",
    "b .Lvec_dabt",
    "bkpt #0x8014",
    "b .Lvec_irq",
    "bkpt #0x801c",
    // The vectors run in the mirror of ITCM at 0, so the handlers are reached by address.
    ".section .itcm.calico_vectors, \"ax\", %progbits",
    ".arm",
    ".balign 4",
    ".Lvec_rst: ldr pc, .Lptr_rst",
    ".Lvec_und: ldr pc, .Lptr_und",
    ".Lvec_svc: ldr pc, .Lptr_svc",
    ".Lvec_pabt: ldr pc, .Lptr_pabt",
    ".Lvec_dabt: ldr pc, .Lptr_dabt",
    ".Lvec_irq: ldr pc, .Lptr_irq",
    ".global __excpt_vectors",
    "__excpt_vectors:",
    ".Lptr_rst: .word __calico_excpt_reset",
    ".Lptr_und: .word __calico_excpt_undefined",
    ".Lptr_svc: .word {bios} + 8",
    ".Lptr_pabt: .word __calico_excpt_prefetch",
    ".Lptr_dabt: .word __calico_excpt_data",
    ".Lptr_irq: .word __calico_irq_entry",
    // Exceptions other than interrupts store the state the way the BIOS does, then call the
    // debug handler. The low bits of the stack pointer tell it what happened: bit 1 is always
    // set here, bit 0 is clear for data aborts.
    ".section .text.calico_exceptions, \"ax\", %progbits",
    ".arm",
    ".balign 4",
    "__calico_excpt_reset:",
    "bkpt #0x8000",
    "__calico_excpt_prefetch:",
    "sub lr, lr, #4",
    "__calico_excpt_undefined:",
    "ldr sp, ={excpt_stack}",
    "orr sp, sp, #3",
    "b .Lexcpt_common",
    "__calico_excpt_data:",
    "sub lr, lr, #8",
    "ldr sp, ={excpt_stack}",
    "orr sp, sp, #2",
    ".Lexcpt_common:",
    "push {{r12, lr}}",
    "mrc p15, 0, r12, c1, c0, 0",
    "mrs lr, spsr",
    "push {{r12, lr}}",
    "bic r12, r12, #{pu_enable}",
    "mcr p15, 0, r12, c1, c0, 0",
    "bic r12, sp, #3",
    "ldr r12, [r12, #0x10]",
    "cmp r12, #0",
    "blxne r12",
    ".Lexcpt_hang: b .Lexcpt_hang",
    ".pool",
    bios = const MM_BIOS,
    excpt_stack = const MM_ENV_EXCPT_STACK_TOP,
    pu_enable = const CP15_CR_PU_ENABLE,
);

global_asm!(
    ".section .bootstub, \"ax\", %progbits",
    ".arm",
    ".balign 4",
    ".global __ds9_bootstub",
    ".type __ds9_bootstub, %function",
    "__ds9_bootstub:",
    "b .Lbootstub",
    ".Lheader:",
    ".ascii \"MOD9\"",
    ".hword 1",
    ".hword .Lbootstub - .Lheader",
    ".word __loadlist_lma",
    ".word __loadlist_start",
    ".word __loadlist_end",
    ".word __twl_loadlist_lma",
    ".word __twl_loadlist_start",
    ".word __twl_loadlist_end",
    ".word 0", // Stack size of the main thread, can be patched
    ".word __dldi_lma",
    ".Lbootstub:",
    "msr cpsr_c, #{masked} | {svc}",
    "ldr r12, ={cr_boot}",
    "mcr p15, 0, r12, c1, c0, 0",
    "mov r0, #0",
    "mcr p15, 0, r0, c7, c5, 0",
    "mcr p15, 0, r0, c7, c6, 0",
    "mcr p15, 0, r0, c7, c10, 4",
    "ldr r0, ={dtcm} | {tcm_16k}",
    "mcr p15, 0, r0, c9, c1, 0",
    // The 32K of ITCM are mirrored up to 0x2000000.
    "mov r0, #{tcm_32m}",
    "mcr p15, 0, r0, c9, c1, 1",
    "orr r12, r12, #{tcm_enable}",
    "mcr p15, 0, r12, c1, c0, 0",
    "ldr sp, =__sp_svc",
    "mov r11, #{io}",
    "strb r11, [r11, #{ime}]",
    "msr cpsr_c, #{masked} | {irq}",
    "ldr sp, =__sp_irq",
    "msr cpsr_c, #{sys}",
    "ldr sp, =__sp_usr",
    // r4 = DSi mode
    "ldr r4, ={scfg_rom}",
    "ldr r4, [r4]",
    "and r4, r4, #3",
    "cmp r4, #1",
    "movne r4, #0",
    // The clock may only change while running from ITCM.
    "adr r0, .Lsync",
    "ldr r1, ={itcm}",
    "mov r2, #.Lsync_end - .Lsync",
    ".Lcopy_sync:",
    "ldr r3, [r0], #4",
    "str r3, [r1], #4",
    "subs r2, r2, #4",
    "bne .Lcopy_sync",
    "ldr r3, =(1 << 3) | (1 << 14) | (1 << 15)",
    "ldr r0, ={itcm}",
    "ldr r5, ={scfg_clk}",
    "blx r0",
    "adr r12, .Lcrt0_load",
    "ldm r12, {{r0-r2}}",
    ".Lcopy_crt0:",
    "ldm r0!, {{r3, r5-r9, r11, r12}}",
    "stm r1!, {{r3, r5-r9, r11, r12}}",
    "cmp r1, r2",
    "bne .Lcopy_crt0",
    "adr r0, .Lheader",
    "ldr pc, =__calico_crt0",
    ".Lcrt0_load:",
    ".word __crt0_lma",
    ".word __crt0_start",
    ".word __crt0_end",
    // Each side counts until it sees the other one change, then goes one further. After that, the
    // ARM9 reports the mode and waits for the end of its memory (r10).
    ".Lsync:",
    "str r3, [r11, #{pxi_cnt}]",
    "ldrb r0, [r11, #{pxi_sync}]",
    "mov r1, #0",
    ".Lsync_wait:",
    "add r1, r1, #1",
    "and r1, r1, #0xf",
    "strb r1, [r11, #{pxi_sync} + 1]",
    "ldrb r2, [r11, #{pxi_sync}]",
    "cmp r0, r2",
    "beq .Lsync_wait",
    "add r1, r1, #1",
    "and r1, r1, #0xf",
    "strb r1, [r11, #{pxi_sync} + 1]",
    "str r4, [r11, #{pxi_send}]",
    ".Lsync_reply:",
    "ldr r0, [r11, #{pxi_cnt}]",
    "tst r0, #1 << 8",
    "bne .Lsync_reply",
    "mov r10, #{pxi_recv}",
    "ldr r10, [r10]",
    "cmp r4, #0",
    "bxeq lr",
    "ldrh r1, [r5]",
    "tst r1, #1",
    "bxne lr",
    "orr r1, r1, #1",
    "mov r2, #8",
    "strh r1, [r5]",
    ".Lclock_wait:",
    "subs r2, r2, #1",
    "bge .Lclock_wait",
    "bx lr",
    ".Lsync_end:",
    ".pool",
    // r0 = header, r4 = DSi mode, r10 = end of memory
    ".section .crt0.entry, \"ax\", %progbits",
    ".arm",
    ".balign 4",
    ".type __calico_crt0, %function",
    "__calico_crt0:",
    // Copying the sections may overwrite the header.
    "sub sp, sp, #40",
    "mov r12, sp",
    "ldm r0!, {{r1-r3, r5, r6}}",
    "stm r12!, {{r1-r3, r5, r6}}",
    "ldm r0, {{r1-r3, r5, r6}}",
    "stm r12, {{r1-r3, r5, r6}}",
    // Main RAM is 16M on DSi, 8M on debug units and 4M otherwise.
    "adr r3, .Lregions",
    "ldr r6, [r3, #4]",
    "cmp r4, #0",
    "orrne r6, r6, #{pu_16m}",
    "bne .Lregions_ready",
    "mov r5, r3",
    "svc 0x0f0000",
    "mov r3, r5",
    "cmp r0, #0",
    "orreq r6, r6, #{pu_4m}",
    "orrne r6, r6, #{pu_8m}",
    ".Lregions_ready:",
    "ldr r0, [r3]",
    "mcr p15, 0, r0, c6, c0, 0",
    "mcr p15, 0, r6, c6, c1, 0",
    "mov r0, #0",
    "mcr p15, 0, r0, c6, c2, 0",
    "mcr p15, 0, r0, c6, c3, 0",
    "ldr r0, [r3, #8]",
    "mcr p15, 0, r0, c6, c4, 0",
    "ldr r0, [r3, #12]",
    "mcr p15, 0, r0, c6, c5, 0",
    "ldr r0, [r3, #16]",
    "mcr p15, 0, r0, c6, c6, 0",
    "ldr r0, [r3, #20]",
    "mcr p15, 0, r0, c6, c7, 0",
    // Main RAM is buffered and cached, the BIOS is cached.
    "mov r0, #0x02",
    "mcr p15, 0, r0, c3, c0, 0",
    "mov r0, #0x42",
    "mcr p15, 0, r0, c2, c0, 0",
    "mcr p15, 0, r0, c2, c0, 1",
    "ldr r0, =0x66600060",
    "mcr p15, 0, r0, c5, c0, 3",
    "ldr r0, =0x06330033",
    "mcr p15, 0, r0, c5, c0, 2",
    "mrc p15, 0, r0, c1, c0, 0",
    "ldr r1, ={cr_run}",
    "orr r0, r0, r1",
    "bic r0, r0, #{alt_vectors}",
    "mcr p15, 0, r0, c1, c0, 0",
    "bl __calico_crt0_quiesce",
    "add r0, sp, #8",
    "bl __calico_crt0_load",
    "cmp r4, #0",
    "addne r0, sp, #20",
    "blne __calico_crt0_load",
    // Write back and drop the data cache, then drop the instruction cache.
    "mov r1, #0",
    ".Lflush_way:",
    "mov r0, #0",
    ".Lflush_line:",
    "orr r2, r1, r0",
    "mcr p15, 0, r2, c7, c14, 2",
    "add r0, r0, #{line_sz}",
    "cmp r0, #{dcache_sz} / {dcache_ways}",
    "bne .Lflush_line",
    "adds r1, r1, #1 << 30",
    "bne .Lflush_way",
    "mov r0, #0",
    "mcr p15, 0, r0, c7, c10, 4",
    "mcr p15, 0, r0, c7, c5, 0",
    "mov r0, r4",
    "ldr r1, [sp, #32]",
    "mov r2, r10",
    "add sp, sp, #40",
    "bl {start}",
    "cmp r0, #0",
    "movne sp, r0",
    "bl {run}",
    ".balign 4",
    ".Lregions:",
    ".word {pu_enable} | {pu_64m} | {io}",
    ".word {pu_enable} | {mainram}",
    ".word {pu_enable} | {pu_64k} | {dtcm}",
    ".word {pu_enable} | {pu_32k} | {itcm}",
    ".word {pu_enable} | {pu_32k} | {bios}",
    ".word {pu_enable} | {pu_4k}",
    ".pool",
    masked = const MASKED,
    svc = const ARM_PSR_MODE_SVC,
    irq = const ARM_PSR_MODE_IRQ,
    sys = const ARM_PSR_MODE_SYS,
    cr_boot = const CR_BOOT,
    cr_run = const CR_RUN,
    alt_vectors = const CP15_CR_ALT_VECTORS,
    dtcm = const MM_DTCM,
    itcm = const MM_ITCM,
    bios = const MM_BIOS,
    mainram = const MM_MAINRAM,
    io = const MM_IO,
    tcm_16k = const CP15_TCM_16K,
    tcm_32m = const CP15_TCM_32M,
    tcm_enable = const CP15_CR_DTCM_ENABLE | CP15_CR_ITCM_ENABLE,
    ime = const IO_IME,
    scfg_rom = const MM_IO + IO_SCFG_ROM,
    scfg_clk = const MM_IO + IO_SCFG_CLK,
    pxi_cnt = const IO_PXI_CNT,
    pxi_sync = const IO_PXI_SYNC,
    pxi_send = const IO_PXI_SEND,
    pxi_recv = const MM_IO + IO_PXI_RECV,
    pu_enable = const CP15_PU_ENABLE,
    pu_4k = const CP15_PU_4K,
    pu_32k = const CP15_PU_32K,
    pu_64k = const CP15_PU_64K,
    pu_64m = const CP15_PU_64M,
    pu_4m = const CP15_PU_4M,
    pu_8m = const CP15_PU_8M,
    pu_16m = const CP15_PU_16M,
    line_sz = const ARM_CACHE_LINE_SZ,
    dcache_sz = const ARM_DCACHE_SZ,
    dcache_ways = const ARM_DCACHE_WAYS,
    start = sym start_arm9,
    run = sym run_arm9,
);

unsafe extern "C" {
    static __heap_start_ntr: [u8; 0];
    static __heap_start_twl: [u8; 0];
    static __dtcm_bss_end: [u8; 0];
    static __sp_usr: [u8; 0];
    static __stacksize__: u32;
}

// Programs override this with `main_stack_size!` of the `calico` crate.
global_asm!(
    ".section .rodata.__stacksize__, \"a\", %progbits",
    ".balign 4",
    ".weak __stacksize__",
    "__stacksize__: .word 0",
);

/// Returns the new stack pointer of the main thread, or 0 to stay in DTCM.
unsafe extern "C" fn start_arm9(dsi_mode: u32, stack_override: u32, heap_end: u32) -> u32 {
    REG_EXMEMCNT.modify(|v| {
        v | (EXMEMCNT_GBA_SLOT_ARM7 | EXMEMCNT_NDS_SLOT_ARM7 | EXMEMCNT_MAIN_RAM_PRIO_ARM7) as u16
    });
    let dsi_mode = dsi_mode != 0;

    let addr = |symbol: *const [u8; 0]| symbol as usize as u32;
    let mut heap_start =
        addr(if dsi_mode { &raw const __heap_start_twl } else { &raw const __heap_start_ntr });
    // SAFETY: the symbol is a word in read-only data.
    let stack_size = if stack_override != 0 { stack_override } else { unsafe { __stacksize__ } };
    let mut stack = 0;
    if stack_size > addr(&raw const __sp_usr) - addr(&raw const __dtcm_bss_end) {
        stack = (heap_start + stack_size + 7) & !7;
        heap_start = stack;
    }

    // SAFETY: this is the startup code, and it runs once.
    unsafe { start(dsi_mode, (heap_start, heap_end)) };
    stack
}

unsafe extern "C" fn run_arm9() -> ! {
    // SAFETY: this is the startup code, and it runs once.
    unsafe {
        __calico_init();
        run_constructors();
        __calico_main()
    }
}
