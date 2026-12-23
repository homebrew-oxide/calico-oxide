// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Code that runs before `main`.
//!
//! The loader puts both binaries into main RAM and starts the bootstubs. The processors tell each
//! other that they are alive, then the ARM7 sets itself up while the ARM9 waits. Right before the
//! `main` of the ARM7, it allows the ARM9 to continue, and the ARM9 may overwrite the load area
//! of the ARM7 from then on.

use crate::{cell::IrqCell, irq, kernel};
use calico_abi::psr::*;
use core::mem::MaybeUninit;

#[cfg(not(any(target_feature = "v5te", calico_gba)))]
mod arm7;
#[cfg(target_feature = "v5te")]
mod arm9;
#[cfg(not(calico_gba))]
mod crt0;
#[cfg(calico_gba)]
mod gba;

#[cfg(calico_gba)]
pub use gba::*;

const MASKED: u32 = ARM_PSR_I | ARM_PSR_F;

unsafe extern "C" {
    static __init_array_start: [unsafe extern "C" fn(); 0];
    static __init_array_end: [unsafe extern "C" fn(); 0];

    /// Brings up the services that every program needs. Defined by the `calico` crate.
    #[cfg(not(calico_gba))]
    fn __calico_init();
    /// Runs the program. Defined by the `entry!` macro of the `calico` crate.
    fn __calico_main() -> !;
}

static HEAP: IrqCell<Option<(u32, u32)>> = IrqCell::new(None);
#[cfg(not(calico_gba))]
static DSI_MODE: IrqCell<bool> = IrqCell::new(false);

/// Whether the program runs in DSi mode, with the additional memory and hardware.
#[cfg(not(calico_gba))]
#[doc(alias = "systemIsTwlMode")]
pub fn is_dsi_mode() -> bool {
    DSI_MODE.with(|dsi| *dsi)
}

/// Hands out the main RAM (on the GBA the EWRAM) that the program does not occupy. Returns `None` after the first call.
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
#[cold]
#[inline(never)]
unsafe fn start(dsi_mode: bool, heap: (u32, u32)) {
    #[cfg(not(calico_gba))]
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
