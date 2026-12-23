// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Code that runs before `main`.
//!
//! The loader puts both binaries into main RAM and starts the bootstubs. The processors tell each
//! other that they are alive, then the ARM7 sets itself up while the ARM9 waits. Right before the
//! `main` of the ARM7, it allows the ARM9 to continue, and the ARM9 may overwrite the load area
//! of the ARM7 from then on.

use crate::{cell::IrqCell, irq, kernel};
use calico_abi::{io::*, mm::*, ndma::*, psr::*};
use core::{arch::global_asm, mem::MaybeUninit};

#[cfg(not(target_feature = "v5te"))]
mod arm7;
#[cfg(target_feature = "v5te")]
mod arm9;

const MASKED: u32 = ARM_PSR_I | ARM_PSR_F;

const NDMA_G_CONFIG: u32 =
    NDMA_G_ROUND_ROBIN | ndma_g_rr_cycles(if cfg!(target_feature = "v5te") { 32 } else { 16 });

global_asm!(
    ".section .crt0.common, \"ax\", %progbits",
    ".arm",
    ".balign 4",
    // Stops DMA channels and timers. r4 = DSi mode, clobbers r0-r2.
    ".global __calico_crt0_quiesce",
    ".type __calico_crt0_quiesce, %function",
    "__calico_crt0_quiesce:",
    "mov r0, #0",
    "mov r1, #{io}",
    "strh r0, [r1, #{dma0}]",
    "strh r0, [r1, #{dma1}]",
    "strh r0, [r1, #{dma2}]",
    "strh r0, [r1, #{dma3}]",
    "add r1, r1, #{timers}",
    "strh r0, [r1, #2]",
    "strh r0, [r1, #6]",
    "strh r0, [r1, #10]",
    "strh r0, [r1, #14]",
    "cmp r4, #0",
    "bxeq lr",
    "ldr r1, ={ndma}",
    "ldr r2, ={ndma_config}",
    "str r2, [r1]",
    "str r0, [r1, #0x1c]",
    "str r0, [r1, #0x38]",
    "str r0, [r1, #0x54]",
    "str r0, [r1, #0x70]",
    "bx lr",
    ".pool",
    // Copies the sections of the load list at r0 into place and clears what follows them.
    ".global __calico_crt0_load",
    ".type __calico_crt0_load, %function",
    "__calico_crt0_load:",
    "push {{r4-r9, lr}}",
    "ldm r0, {{r4-r6}}",
    ".Lcrt0_next_section:",
    "cmp r5, r6",
    "popeq {{r4-r9, lr}}",
    "bxeq lr",
    "ldm r5!, {{r7-r9}}",
    ".Lcrt0_copy:",
    "cmp r7, r8",
    "ldrlo r0, [r4], #4",
    "strlo r0, [r7], #4",
    "blo .Lcrt0_copy",
    "mov r0, #0",
    ".Lcrt0_clear:",
    "cmp r7, r9",
    "strlo r0, [r7], #4",
    "blo .Lcrt0_clear",
    "b .Lcrt0_next_section",
    io = const MM_IO,
    dma0 = const io_dmaxcnt(0) + 2,
    dma1 = const io_dmaxcnt(1) + 2,
    dma2 = const io_dmaxcnt(2) + 2,
    dma3 = const io_dmaxcnt(3) + 2,
    timers = const io_tmxcnt(0),
    ndma = const MM_IO + IO_NDMAGCNT,
    ndma_config = const NDMA_G_CONFIG,
);
const _: () = assert!(io_ndmaxcnt(0) == IO_NDMAGCNT + 0x1c && io_ndmaxcnt(3) == IO_NDMAGCNT + 0x70);

unsafe extern "C" {
    static __init_array_start: [unsafe extern "C" fn(); 0];
    static __init_array_end: [unsafe extern "C" fn(); 0];

    /// Brings up the services that every program needs. Defined by the `calico` crate.
    fn __calico_init();
    /// Runs the program. Defined by the `entry!` macro of the `calico` crate.
    fn __calico_main() -> !;
}

static HEAP: IrqCell<Option<(u32, u32)>> = IrqCell::new(None);
static DSI_MODE: IrqCell<bool> = IrqCell::new(false);

/// Whether the program runs in DSi mode, with the additional memory and hardware.
#[doc(alias = "systemIsTwlMode")]
pub fn is_dsi_mode() -> bool {
    DSI_MODE.with(|dsi| *dsi)
}

/// Hands out the main RAM that the program does not occupy. Returns `None` after the first call.
pub fn take_heap() -> Option<&'static mut [MaybeUninit<u8>]> {
    let (start, end) = HEAP.with(Option::take)?;
    // SAFETY: the linker script and the startup handshake leave this range to the program, and it
    // is only handed out once.
    Some(unsafe {
        core::slice::from_raw_parts_mut(start as usize as *mut _, (end - start) as usize)
    })
}

/// Common part of the startup, once all sections are in place.
///
/// # Safety
///
/// Only the startup code may call this, once.
unsafe fn start(dsi_mode: bool, heap: (u32, u32)) {
    DSI_MODE.with(|dsi| *dsi = dsi_mode);
    HEAP.with(|h| *h = Some(heap));
    irq::init(dsi_mode);
    // SAFETY: called once, before any other thread exists.
    unsafe { kernel::init() };
}

/// Runs the constructors that object files registered.
///
/// # Safety
///
/// Only the startup code may call this, once.
unsafe fn run_constructors() {
    let start = (&raw const __init_array_start).cast::<unsafe extern "C" fn()>();
    let end = (&raw const __init_array_end).cast();
    let mut next = start;
    while next != end {
        // SAFETY: the linker script puts the array between the two symbols, and constructors
        // expect to run once before `main`.
        unsafe {
            (*next)();
            next = next.add(1);
        }
    }
}
