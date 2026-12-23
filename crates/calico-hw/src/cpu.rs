// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Program status register, interrupt masking and atomic swaps.
//!
//! The ARM7 runs Thumb code by default, which cannot reach the status register, so these
//! functions always use the ARM instruction set.

use calico_abi::psr::*;
use core::{arch::asm, marker::PhantomData};

const MASK_BITS: u32 = ARM_PSR_I | ARM_PSR_F;

/// Registers of a thread that is not running.
#[doc(alias = "ArmContext")]
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Context {
    pub r: [u32; 16],
    pub psr: u32,
    /// Supervisor stack, used by BIOS calls.
    pub sp_svc: u32,
}
const _: () = assert!(size_of::<Context>() == 18 * 4);

impl Context {
    pub const ZERO: Self = Self { r: [0; 16], psr: 0, sp_svc: 0 };
}

/// Keeps the compiler from moving memory accesses across this point.
#[doc(alias = "armCompilerBarrier")]
#[inline(always)]
pub fn compiler_barrier() {
    // A `compiler_fence` becomes a call to a function that does not exist on these processors.
    // SAFETY: there is no instruction.
    unsafe { asm!("", options(nostack, preserves_flags)) };
}

/// Stops in emulators that recognize the pattern. Does nothing on hardware.
#[doc(alias = "armSoftBreakpoint")]
#[inline(always)]
pub fn soft_breakpoint() {
    // SAFETY: the instruction has no effect.
    unsafe { asm!("mov r11, r11", options(nomem, nostack, preserves_flags)) }
}

#[doc(alias = "armGetCpsr")]
#[instruction_set(arm::a32)]
pub fn cpsr() -> u32 {
    let psr;
    // SAFETY: reading the status register has no side effects.
    unsafe { asm!("mrs {}, cpsr", out(reg) psr, options(nomem, nostack, preserves_flags)) }
    psr
}

/// Writes the mode and interrupt mask bits.
///
/// # Safety
///
/// Changing the mode switches to another stack, and clearing the mask bits ends every
/// interrupt-masked section of the caller.
#[doc(alias = "armSetCpsrC")]
#[instruction_set(arm::a32)]
pub unsafe fn set_cpsr_c(value: u32) {
    // SAFETY: the caller upholds the requirements.
    unsafe { asm!("msr cpsr_c, {}", in(reg) value, options(preserves_flags)) }
}

/// # Safety
///
/// Only the exception modes have a saved status register.
#[doc(alias = "armGetSpsr")]
#[instruction_set(arm::a32)]
pub unsafe fn spsr() -> u32 {
    let psr;
    // SAFETY: the caller runs in an exception mode.
    unsafe { asm!("mrs {}, spsr", out(reg) psr, options(nomem, nostack, preserves_flags)) }
    psr
}

/// # Safety
///
/// Only the exception modes have a saved status register, and it decides the state that the
/// handler returns to.
#[doc(alias = "armSetSpsr")]
#[instruction_set(arm::a32)]
pub unsafe fn set_spsr(value: u32) {
    // SAFETY: the caller upholds the requirements.
    unsafe { asm!("msr spsr, {}", in(reg) value, options(nomem, nostack, preserves_flags)) }
}

/// Stores `value` at `addr` and returns the old word in one bus transaction.
///
/// # Safety
///
/// `addr` has to be aligned and valid for reads and writes.
#[doc(alias = "armSwapWord")]
#[instruction_set(arm::a32)]
pub unsafe fn swap_word(value: u32, addr: *mut u32) -> u32 {
    let old;
    // SAFETY: the caller passes a valid address.
    unsafe {
        asm!("swp {old}, {new}, [{addr}]", old = out(reg) old, new = in(reg) value,
            addr = in(reg) addr, options(nostack, preserves_flags));
    }
    old
}

/// Stores `value` at `addr` and returns the old byte in one bus transaction.
///
/// # Safety
///
/// `addr` has to be valid for reads and writes.
#[doc(alias = "armSwapByte")]
#[instruction_set(arm::a32)]
pub unsafe fn swap_byte(value: u8, addr: *mut u8) -> u8 {
    let old: u32;
    // SAFETY: the caller passes a valid address.
    unsafe {
        asm!("swpb {old}, {new}, [{addr}]", old = out(reg) old, new = in(reg) u32::from(value),
            addr = in(reg) addr, options(nostack, preserves_flags));
    }
    old as u8
}

/// Whether an interrupt handler is running.
pub fn in_irq() -> bool {
    cpsr() & ARM_PSR_MODE_MASK == ARM_PSR_MODE_IRQ
}

/// Masks interrupts until it is dropped.
///
/// The mask belongs to the thread. When the thread blocks, others run with their own mask, and it
/// is masked again once it continues.
#[doc(alias = "ArmIrqState")]
#[must_use = "interrupts are unmasked again when the guard is dropped"]
pub struct IrqGuard {
    saved: u32,
    _not_send: PhantomData<*mut ()>,
}

impl IrqGuard {
    #[doc(alias = "armIrqLockByPsr")]
    #[inline]
    pub fn new() -> Self {
        let psr = cpsr();
        // SAFETY: the mode stays the same, and masking interrupts is always allowed.
        unsafe { set_cpsr_c(psr | MASK_BITS) }
        Self { saved: psr & MASK_BITS, _not_send: PhantomData }
    }
}

impl Default for IrqGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for IrqGuard {
    #[doc(alias = "armIrqUnlockByPsr")]
    #[inline]
    fn drop(&mut self) {
        // SAFETY: the mode stays the same, and the mask returns to its state before `new`.
        unsafe { set_cpsr_c(cpsr() & !MASK_BITS | self.saved) }
    }
}

/// Runs `f` with interrupts masked.
pub fn without_irqs<R>(f: impl FnOnce() -> R) -> R {
    let _guard = IrqGuard::new();
    f()
}
