// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

use super::*;
use crate::{
    bios,
    mem::{APP_TWL_HEADER, ARGV_HEADER, TWL_DEVICE_LIST, clear_range},
    regs::{REG_GPIO_CNT, REG_GPIO_IRQ, REG_PXI_SEND, REG_RCNT},
    shared_field,
};
use calico_abi::{env::*, gpio::*, io::*, mm::*, mm_env::*};
use core::{arch::global_asm, mem::offset_of};

global_asm!(
    ".section .bootstub, \"ax\", %progbits",
    ".arm",
    ".balign 4",
    ".global __ds7_bootstub",
    ".type __ds7_bootstub, %function",
    "__ds7_bootstub:",
    "b .Lbootstub",
    ".Lheader:",
    ".ascii \"MOD7\"",
    ".hword 1",
    ".hword .Lbootstub - .Lheader",
    ".word __loadlist_lma",
    ".word __loadlist_start",
    ".word __loadlist_end",
    ".word __twl_loadlist_lma",
    ".word __twl_loadlist_start",
    ".word __twl_loadlist_end",
    ".Lbootstub:",
    "msr cpsr_c, #{masked} | {svc}",
    "ldr sp, =__sp_svc",
    "mov r11, #{io}",
    "strb r11, [r11, #{ime}]",
    "ldr r12, =__irq_vector",
    "ldr r1, =__calico_irq_entry",
    "str r1, [r12]",
    "msr cpsr_c, #{masked} | {irq}",
    "ldr sp, =__sp_irq",
    "msr cpsr_c, #{sys}",
    "ldr sp, =__sp_usr",
    // The ARM9 may still be using main RAM heavily, so the handshake runs from the stack.
    "adr r0, .Lsync",
    "sub r1, sp, #.Lsync_end - .Lsync",
    ".Lcopy_sync:",
    "ldr r2, [r0], #4",
    "str r2, [r1], #4",
    "cmp r1, sp",
    "bne .Lcopy_sync",
    "adr lr, .Lsynced",
    "ldr r3, =(1 << 3) | (1 << 14) | (1 << 15)",
    "sub pc, sp, #.Lsync_end - .Lsync",
    ".Lsynced:",
    // r4 = DSi mode
    "bl __calico_crt0_quiesce",
    // The DSi sections live in WRAM_A.
    "cmp r4, #0",
    "ldrne r0, ={mbk_setting}",
    "ldrne r0, [r0]",
    "ldrne r1, ={mbk_map_a}",
    "strne r0, [r1]",
    "adr r5, .Lheader",
    "add r0, r5, #8",
    "bl __calico_crt0_load",
    "cmp r4, #0",
    "addne r0, r5, #20",
    "blne __calico_crt0_load",
    "mov r0, r4",
    "ldr r12, ={start}",
    "bx r12",
    // Each side counts until it sees the other one change, then goes one further. After that, the
    // ARM9 reports the mode.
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
    ".Lsync_mode:",
    "ldr r0, [r11, #{pxi_cnt}]",
    "tst r0, #1 << 8",
    "bne .Lsync_mode",
    "mov r4, #{pxi_recv}",
    "ldr r4, [r4]",
    "bx lr",
    ".Lsync_end:",
    ".pool",
    masked = const MASKED,
    svc = const ARM_PSR_MODE_SVC,
    irq = const ARM_PSR_MODE_IRQ,
    sys = const ARM_PSR_MODE_SYS,
    io = const MM_IO,
    ime = const IO_IME,
    pxi_cnt = const IO_PXI_CNT,
    pxi_sync = const IO_PXI_SYNC,
    pxi_recv = const MM_IO + IO_PXI_RECV,
    mbk_setting =
        const MM_ENV_APP_TWL_HEADER as usize + offset_of!(TwlHeader, arm7_mbk_map_settings),
    mbk_map_a = const MM_IO + IO_MBK_MAP_A,
    start = sym start_arm7,
);

unsafe extern "C" {
    static __main_start: [u8; 0];
    static __heap_start: [u8; 0];
    static __heap_end: [u8; 0];
}

unsafe extern "C" fn start_arm7(dsi_mode: u32) -> ! {
    let dsi_mode = dsi_mode != 0;
    for (addr, size) in [
        (MM_ENV_FREE_D000, MM_ENV_FREE_D000_SZ),
        (MM_ENV_FREE_F000, MM_ENV_FREE_F000_SZ),
        (MM_ENV_FREE_FCF0, MM_ENV_FREE_FCF0_SZ),
        (MM_ENV_FREE_FDA0, MM_ENV_FREE_FDA0_SZ),
        (MM_ENV_FREE_FF60, MM_ENV_FREE_FF60_SZ),
    ] {
        // SAFETY: these shared areas are free for calico, and the ARM9 is still waiting.
        unsafe { clear_range(addr, size) };
    }

    REG_RCNT.write((RCNT_MODE_GPIO | RCNT_SI_IRQ_ENABLE | RCNT_SI_DIR_OUT | RCNT_SI) as u16);
    if dsi_mode {
        let enable = GPIO_PIN_SOUND_ENABLE;
        REG_GPIO_CNT.write((gpio_cnt_dir_out(enable) | gpio_cnt_pin(enable)) as u16);
        REG_GPIO_IRQ.write(gpio_irq_enable(GPIO_PIN_MCUIRQ) as u16);
    }

    let addr = |symbol: *const [u8; 0]| symbol as usize as u32;
    let heap = (addr(&raw const __heap_start), addr(&raw const __heap_end));
    // SAFETY: this is the startup code, and it runs once.
    unsafe {
        start(dsi_mode, heap);
        setup_argv(dsi_mode);
        __calico_init();
        run_constructors();
    }

    // The ARM9 gets all main RAM below the part of the ARM7.
    let mut arm9_end = addr(&raw const __main_start);
    if !dsi_mode {
        arm9_end -= MM_MAINRAM_SZ_TWL - MM_MAINRAM_SZ_NTR;
        if bios::is_debugger() {
            arm9_end += MM_MAINRAM_SZ_DBG - MM_MAINRAM_SZ_NTR;
        }
    }
    REG_PXI_SEND.write(arm9_end);
    // SAFETY: this is the startup code, and it runs once.
    unsafe { __calico_main() }
}

/// Moves the arguments to shared memory and builds the table that both processors read.
///
/// # Safety
///
/// Only the startup code may call this, while the ARM9 waits.
unsafe fn setup_argv(dsi_mode: bool) {
    let mut boot_name = None;
    if dsi_mode {
        let list = shared_field!(APP_TWL_HEADER, device_list_ram_address).read();
        let list = list as usize as *const TwlDeviceList;
        let shared = TWL_DEVICE_LIST.as_ptr();
        // SAFETY: the loader stores either 0 or the address of a list in main RAM.
        unsafe {
            if list.is_null() || (*list).argv0[0] == 0 {
                clear_range(MM_ENV_TWL_DEVICE_LIST, size_of::<TwlDeviceList>() as u32);
            } else {
                core::ptr::copy(list, shared, 1);
                boot_name = Some(MM_ENV_TWL_DEVICE_LIST + offset_of!(TwlDeviceList, argv0) as u32);
            }
        }
    }

    let mut header = ARGV_HEADER.read();
    let memory = MM_ENV_FREE_F000 as usize as *mut u8;
    let table;
    let mut count = 0;
    if header.magic == ENV_NDS_ARGV_MAGIC {
        let size = header.args_str_size.min(MM_ENV_FREE_F000_SZ - 8) as usize;
        // SAFETY: the loader passes a string in main RAM. The target is free, `size` leaves room
        // for the end of the table, and the loop stops when the area is full.
        unsafe {
            core::ptr::copy(header.args_str as usize as *const u8, memory, size);
            table = memory.add((size + 4) & !3).cast::<u32>();
            let room = (MM_ENV_FREE_F000_SZ as usize - ((size + 4) & !3)) / 4 - 1;
            let args = core::slice::from_raw_parts(memory, size);
            for start in split_args(args).take(room) {
                table.add(count).write(MM_ENV_FREE_F000 + start as u32);
                count += 1;
            }
            if size != 0 {
                memory.add(size - 1).write(0);
            }
        }
        header.args_str = MM_ENV_FREE_F000;
        header.args_str_size = size as u32;
    } else {
        header = NdsArgvHeader {
            magic: ENV_NDS_ARGV_MAGIC,
            args_str: 0,
            args_str_size: 0,
            argc: 0,
            argv: 0,
            argv_end: 0,
            dslink_host_ipv4: 0,
        };
        table = memory.cast();
        if let Some(name) = boot_name {
            // SAFETY: the area is free and much larger than the table.
            unsafe { table.write(name) };
            count = 1;
        }
    }
    // SAFETY: both branches leave room for the terminator.
    unsafe { table.add(count).write(0) };
    header.argc = count as i32;
    header.argv = table as usize as u32;
    header.argv_end = header.argv + (count as u32 + 1) * 4;
    ARGV_HEADER.write(header);
}
