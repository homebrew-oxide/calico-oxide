// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Leaves the program and starts another one.

use core::arch::asm;
#[cfg(not(target_feature = "v5te"))]
use core::arch::global_asm;

/// Switches the memory protection and the caches off and jumps to `entry`.
///
/// # Safety
///
/// Interrupts have to be masked, the data cache has to be flushed, and `entry` has to be the start
/// of a program for the ARM9 in main RAM.
#[cfg(target_feature = "v5te")]
pub unsafe fn jump(entry: u32) -> ! {
    use calico_abi::cp15::*;
    let off =
        CP15_CR_PU_ENABLE | CP15_CR_DCACHE_ENABLE | CP15_CR_ICACHE_ENABLE | CP15_CR_ROUND_ROBIN;
    // SAFETY: the caller upholds the requirements. Nothing uses the stack afterwards.
    unsafe {
        asm!(
            "mrc p15, 0, r2, c1, c0, 0",
            "bic r2, r2, r1",
            "mcr p15, 0, r2, c1, c0, 0",
            "bx r0",
            in("r0") entry,
            in("r1") off,
            options(noreturn),
        )
    }
}

/// Values for the WRAM mapping registers of the DSi.
#[cfg(not(target_feature = "v5te"))]
#[derive(Clone, Copy)]
#[repr(C)]
pub struct WramMapping {
    pub slot_write_protect: u32,
    pub maps: [u32; 3],
}

#[cfg(not(target_feature = "v5te"))]
impl WramMapping {
    /// The mapping that is in use.
    pub fn current() -> Self {
        use crate::regs::mbk;
        // SAFETY: this only reads the registers.
        unsafe {
            Self {
                slot_write_protect: mbk::slot_write_protect().read(),
                maps: [mbk::map_a().read(), mbk::map_b().read(), mbk::map_c().read()],
            }
        }
    }
}

// This has to run from main RAM, because it replaces WRAM.
#[cfg(not(target_feature = "v5te"))]
global_asm!(
    ".section .main.calico_chainload, \"ax\", %progbits",
    ".arm",
    ".balign 4",
    ".global __calico_replace_wram",
    ".type __calico_replace_wram, %function",
    // r0 = target, r1 = source, r2 = words, r3 = mapping or 0, r4 = entry
    "__calico_replace_wram:",
    "cmp r3, #0",
    "ldmne r3, {{r5-r8}}",
    ".Lreplace_copy:",
    "cmp r2, #0",
    "ldrne r12, [r1], #4",
    "strne r12, [r0], #4",
    "subne r2, r2, #1",
    "bne .Lreplace_copy",
    "cmp r3, #0",
    "ldrne r12, ={map_a}",
    "strne r5, [r12, #{protect} - {map_a}]",
    "stmne r12, {{r6-r8}}",
    "bx r4",
    ".pool",
    map_a = const calico_abi::mm::MM_IO + calico_abi::io::IO_MBK_MAP_A,
    protect = const calico_abi::mm::MM_IO + calico_abi::io::IO_MBK_SLOTWRPROT,
);

/// Copies `words` words from `src` to `dst`, applies `mapping` and jumps to `entry`.
///
/// # Safety
///
/// Interrupts have to be masked, and `entry` has to be the start of a program for the ARM7 once the
/// copy is done.
#[cfg(not(target_feature = "v5te"))]
#[instruction_set(arm::a32)]
pub unsafe fn jump(
    dst: *mut u32,
    src: *const u32,
    words: usize,
    mapping: Option<&WramMapping>,
    entry: u32,
) -> ! {
    let mapping = mapping.map_or(core::ptr::null(), core::ptr::from_ref);
    // SAFETY: the caller upholds the requirements. Nothing uses the stack after the values are
    // loaded.
    unsafe {
        asm!(
            "mov r4, {entry}",
            "ldr r12, =__calico_replace_wram",
            "bx r12",
            entry = in(reg) entry,
            in("r0") dst,
            in("r1") src,
            in("r2") words,
            in("r3") mapping,
            options(noreturn),
        )
    }
}
