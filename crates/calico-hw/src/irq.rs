// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Interrupt controller and dispatch.
//!
//! Handlers run in interrupt mode on a stack of 1 KB, with interrupts masked. They can wake
//! threads, but they must not block.

use crate::{
    cell::IrqCell,
    cpu::{self, compiler_barrier},
    kernel,
    regs::Reg,
};
#[cfg(calico_gba)]
use calico_abi::gba::io::*;
#[cfg(not(calico_gba))]
use calico_abi::io::*;
use calico_abi::psr::*;
use core::{arch::global_asm, marker::PhantomData};

#[doc(alias = "IrqMask")]
pub type Mask = u32;
#[doc(alias = "IrqHandler")]
pub type Handler = fn();

/// Number of interrupts, including those of the second controller of the ARM7.
pub const HANDLERS: usize = if cfg!(calico_gba) {
    16
} else if cfg!(target_feature = "v5te") {
    32
} else {
    64
};

static TABLE: IrqCell<[Option<Handler>; HANDLERS]> = IrqCell::new([None; HANDLERS]);

#[cfg(calico_gba)]
type Word = u16;
#[cfg(not(calico_gba))]
type Word = u32;

/// Register of the interrupt controller. The kernel relies on these, so they are not public.
struct Controller(Reg<Word>);

impl Controller {
    const fn at(offset: u32) -> Self {
        // SAFETY: only called with the offsets of the registers below. Handlers are safe functions
        // and the dispatcher copes with interrupts that have none.
        Self(unsafe { Reg::at(offset) })
    }

    fn read(&self) -> u32 {
        #[allow(clippy::useless_conversion, reason = "registers of the GBA are smaller")]
        self.0.read().into()
    }

    fn write(&self, value: u32) {
        self.0.write(value as Word);
    }

    fn modify(&self, f: impl FnOnce(u32) -> u32) {
        self.write(f(self.read()));
    }
}

const REG_IME: Controller = Controller::at(IO_IME);
const REG_IE: Controller = Controller::at(IO_IE);
const REG_IF: Controller = Controller::at(IO_IF);
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
const REG_IE2: Controller = Controller::at(calico_abi::io::arm7::IO_IE2);
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
const REG_IF2: Controller = Controller::at(calico_abi::io::arm7::IO_IF2);

pub(crate) fn init(_dsi_mode: bool) {
    REG_IE.write(0);
    REG_IF.write(!0);
    #[cfg(not(any(target_feature = "v5te", calico_gba)))]
    if _dsi_mode {
        REG_IE2.write(0);
        REG_IF2.write(!0);
    }
    REG_IME.write(1);
}

/// Holds back all interrupts in the controller until it is dropped.
///
/// Unlike [`cpu::IrqGuard`] this is not part of the thread state, so do not block while holding it.
#[doc(alias = "IrqState")]
#[must_use = "interrupts are released again when the guard is dropped"]
pub struct ControllerGuard {
    saved: u32,
    _not_send: PhantomData<*mut ()>,
}

impl ControllerGuard {
    #[doc(alias = "irqLock")]
    pub fn new() -> Self {
        compiler_barrier();
        let saved = REG_IME.read();
        REG_IME.write(0);
        compiler_barrier();
        Self { saved, _not_send: PhantomData }
    }
}

impl Default for ControllerGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ControllerGuard {
    #[doc(alias = "irqUnlock")]
    fn drop(&mut self) {
        compiler_barrier();
        REG_IME.write(self.saved);
        compiler_barrier();
    }
}

fn set_range(first: usize, mask: Mask, handler: Option<Handler>) {
    TABLE.with(|table| {
        for (i, slot) in table[first..].iter_mut().take(32).enumerate() {
            if mask >> i & 1 != 0 {
                *slot = handler;
            }
        }
    });
}

/// Assigns `handler` to every interrupt in `mask`, replacing the previous ones.
#[doc(alias = "irqSet")]
pub fn set(mask: Mask, handler: Handler) {
    set_range(0, mask, Some(handler));
}

#[doc(alias = "irqClear")]
pub fn clear(mask: Mask) {
    set_range(0, mask, None);
}

#[doc(alias = "irqEnable")]
pub fn enable(mask: Mask) {
    cpu::without_irqs(|| REG_IE.modify(|ie| ie | mask));
}

#[doc(alias = "irqDisable")]
pub fn disable(mask: Mask) {
    cpu::without_irqs(|| REG_IE.modify(|ie| ie & !mask));
}

/// Interrupts that are switched on.
#[doc(alias = "REG_IE")]
pub fn enabled() -> Mask {
    REG_IE.read()
}

/// Replaces the set of interrupts that are switched on and returns the old one.
pub fn replace_enabled(mask: Mask) -> Mask {
    cpu::without_irqs(|| {
        let old = REG_IE.read();
        REG_IE.write(mask);
        old
    })
}

/// Interrupts that were raised and not handled yet.
#[doc(alias = "REG_IF")]
pub fn pending() -> Mask {
    REG_IF.read()
}

/// Forgets the pending interrupts in `mask`.
pub fn acknowledge(mask: Mask) {
    REG_IF.write(mask);
}

/// Second interrupt controller, which only exists in DSi mode.
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
pub mod second {
    use super::*;

    #[doc(alias = "irqSet2")]
    pub fn set(mask: Mask, handler: Handler) {
        set_range(32, mask, Some(handler));
    }

    #[doc(alias = "irqClear2")]
    pub fn clear(mask: Mask) {
        set_range(32, mask, None);
    }

    #[doc(alias = "irqEnable2")]
    pub fn enable(mask: Mask) {
        cpu::without_irqs(|| REG_IE2.modify(|ie| ie | mask));
    }

    #[doc(alias = "irqDisable2")]
    pub fn disable(mask: Mask) {
        cpu::without_irqs(|| REG_IE2.modify(|ie| ie & !mask));
    }

    #[doc(alias = "REG_IE2")]
    pub fn enabled() -> Mask {
        REG_IE2.read()
    }

    pub fn replace_enabled(mask: Mask) -> Mask {
        cpu::without_irqs(|| {
            let old = REG_IE2.read();
            REG_IE2.write(mask);
            old
        })
    }

    #[doc(alias = "REG_IF2")]
    pub fn pending() -> Mask {
        REG_IF2.read()
    }

    pub fn acknowledge(mask: Mask) {
        REG_IF2.write(mask);
    }
}

unsafe extern "C" {
    static mut __irq_flags: Word;
    #[cfg(not(any(target_feature = "v5te", calico_gba)))]
    static mut __irq_flags2: u32;
}

/// Interrupts that were handled since the last wait for them. The BIOS uses the same words.
pub(crate) fn update_flags(bank: usize, f: impl FnOnce(u32) -> u32) {
    // SAFETY: interrupts are masked meanwhile.
    cpu::without_irqs(|| unsafe { update_flags_masked(bank, f) });
}

/// # Safety
///
/// Interrupts have to be masked.
#[inline(always)]
pub(crate) unsafe fn update_flags_masked(bank: usize, f: impl FnOnce(u32) -> u32) {
    #[cfg(any(target_feature = "v5te", calico_gba))]
    let flags = {
        debug_assert!(bank == 0);
        &raw mut __irq_flags
    };
    #[cfg(not(any(target_feature = "v5te", calico_gba)))]
    let flags = if bank == 0 { &raw mut __irq_flags } else { &raw mut __irq_flags2 };
    // SAFETY: the linker script reserves the words, and nothing else runs meanwhile.
    #[allow(clippy::useless_conversion, reason = "the flags of the GBA are smaller")]
    unsafe {
        flags.write_volatile(f(flags.read_volatile().into()) as Word);
    }
}

fn next_pending() -> Option<(usize, u32)> {
    let pending = REG_IE.read() & REG_IF.read();
    if pending != 0 {
        return Some((0, pending));
    }
    #[cfg(not(any(target_feature = "v5te", calico_gba)))]
    {
        // Reads as 0 in DS mode.
        let pending = REG_IE2.read() & REG_IF2.read();
        if pending != 0 {
            return Some((1, pending));
        }
    }
    None
}

/// Handles the pending interrupt with the lowest number. Returns the contexts to load (low word)
/// and to save (high word), or 0 when the interrupted thread continues.
///
/// Its own work has to end before the next horizontal blank of the GBA, 1232 cycles later, so what
/// it needs is inlined into this ARM code in fast memory instead of running from the cartridge.
#[cfg_attr(
    any(target_feature = "v5te", calico_gba),
    unsafe(link_section = ".itcm.calico_dispatch")
)]
#[instruction_set(arm::a32)]
extern "C" fn dispatch() -> u64 {
    let Some((bank, pending)) = next_pending() else { return 0 };
    let id = pending.trailing_zeros();
    let bit = 1 << id;
    #[cfg(not(any(target_feature = "v5te", calico_gba)))]
    if bank == 1 {
        REG_IF2.write(bit);
    }
    if bank == 0 {
        REG_IF.write(bit);
    }
    // SAFETY: interrupt mode runs with interrupts masked.
    let handler = unsafe {
        update_flags_masked(bank, |flags| flags | bit);
        // A running `with` masks interrupts, so there is none.
        (*TABLE.as_ptr())[bank * 32 + id as usize]
    };
    if let Some(handler) = handler {
        handler();
    }
    // SAFETY: as above, and handlers leave them masked.
    unsafe { kernel::finish_irq(bank, bit) }
}

// The ARM9 vector leads here directly. On the ARM7 and the GBA the BIOS has already saved the same registers
// and calls this like a function.
global_asm!(
    ".section .itcm.calico_irq_entry, \"ax\", %progbits",
    ".arm",
    ".balign 4",
    ".global __calico_irq_entry",
    ".type __calico_irq_entry, %function",
    "__calico_irq_entry:",
    ".if {arm9}",
    "sub lr, lr, #4",
    "push {{r0-r3, r12, lr}}",
    "bl {dispatch}",
    "cmp r0, #0",
    // One `ldm` with `pc` and `^` would do, but the recompiler of melonDS then adds to the stack
    // pointer of the interrupted thread instead of this one.
    "popeq {{r0-r3, r12, lr}}",
    "movseq pc, lr",
    ".else",
    "push {{r12, lr}}",
    "bl {dispatch}",
    "pop {{r12, lr}}",
    "cmp r0, #0",
    "bxeq lr",
    ".endif",
    // r0 = context to load, r1 = context to save
    "mrs r2, spsr",
    "str r2, [r1, #16 * 4]",
    "pop {{r2, r3}}",
    "stm r1!, {{r2, r3}}",
    "pop {{r2, r3, r12, lr}}",
    ".if {arm9} == 0",
    "sub lr, lr, #4",
    ".endif",
    "stm r1, {{r2-r14}}^",
    "nop",
    "str lr, [r1, #(15 - 2) * 4]",
    "msr cpsr_c, #{masked_svc}",
    "str sp, [r1, #(17 - 2) * 4]",
    "b __calico_context_load",
    ".pool",
    arm9 = const cfg!(target_feature = "v5te") as u32,
    dispatch = sym dispatch,
    masked_svc = const ARM_PSR_I | ARM_PSR_F | ARM_PSR_MODE_SVC,
);
