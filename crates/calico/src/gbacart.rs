// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Cartridge slot of the GBA on the DS and DS Lite.
//!
//! Only one processor at a time can use the slot. Its memory starts at
//! [`MM_CARTROM`](crate::mm::MM_CARTROM) and [`MM_CARTRAM`](crate::mm::MM_CARTRAM).

use crate::{sync::Mutex, system};
use calico_abi::system::EXMEMCNT_GBA_SLOT_ARM7;
use calico_hw::{
    mem::{Shared, TRANSFER},
    regs::REG_EXMEMCNT,
    shared_field,
};

pub use calico_abi::gbacart::*;

/// Timing that the slot had before [`open`].
static STATE: Mutex<u32> = Mutex::new(0);

/// The console has no such slot, or the other processor uses it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotAvailable;

impl core::fmt::Display for NotAvailable {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("the GBA slot is not available")
    }
}

impl core::error::Error for NotAvailable {}

const ARM7_BIT: u16 = EXMEMCNT_GBA_SLOT_ARM7 as u16;

/// The ARM7 cannot change the register, so it publishes its claims here.
fn arm7_claims() -> Shared<u16> {
    shared_field!(TRANSFER, exmemcnt_mirror)
}

fn is_owned_by_arm9() -> bool {
    REG_EXMEMCNT.read() & ARM7_BIT == 0
}

fn is_owned_by_arm7() -> bool {
    arm7_claims().read() & ARM7_BIT != 0
}

fn change_timing(mask: u32, timing: u32) -> u32 {
    let old = REG_EXMEMCNT.read();
    if mask != 0 {
        REG_EXMEMCNT.write(old & !(mask as u16) | (timing & mask) as u16);
    }
    u32::from(old) & GBA_ALL_MASK
}

/// Claims the slot for this processor. This also works without a cartridge.
///
/// The ARM9 cannot touch the memory of the slot before this. It fails while the ARM7 uses a DLDI
/// driver for this slot.
#[allow(unsafe_code)]
#[doc(alias = "gbacartOpen")]
pub fn open() -> Result<(), NotAvailable> {
    if system::is_dsi_mode() {
        return Err(NotAvailable);
    }
    let mut old_timing = STATE.lock();
    if is_open() {
        return Ok(());
    }
    #[cfg(target_feature = "v5te")]
    {
        if is_owned_by_arm7() {
            return Err(NotAvailable);
        }
        REG_EXMEMCNT.modify(|v| v & !ARM7_BIT);
    }
    #[cfg(not(target_feature = "v5te"))]
    {
        if is_owned_by_arm9() {
            return Err(NotAvailable);
        }
        arm7_claims().write(arm7_claims().read() | ARM7_BIT);
    }
    *old_timing = change_timing(GBA_ALL_MASK, GBA_WAIT_ROM_N_18);

    // SAFETY: this region is reserved for the slot, whose memory holds no Rust objects.
    #[cfg(target_feature = "v5te")]
    unsafe {
        use calico_abi::{cp15::*, mm::MM_CARTROM};
        use calico_hw::cp15;
        cp15::set_region_data_perm(2, CP15_PU_PERM_RW);
        cp15::set_region_addr_size(2, MM_CARTROM, CP15_PU_64M);
    }
    Ok(())
}

/// Releases the slot.
#[allow(unsafe_code)]
#[doc(alias = "gbacartClose")]
pub fn close() {
    let old_timing = STATE.lock();
    if !is_open() {
        return;
    }
    change_timing(GBA_ALL_MASK, *old_timing);
    #[cfg(target_feature = "v5te")]
    {
        // SAFETY: as in `open`.
        unsafe { calico_hw::cp15::clear_region(2) };
        REG_EXMEMCNT.modify(|v| v | ARM7_BIT);
    }
    #[cfg(not(target_feature = "v5te"))]
    arm7_claims().write(arm7_claims().read() & !ARM7_BIT);
}

/// Whether this processor owns the slot.
#[doc(alias = "gbacartIsOpen")]
pub fn is_open() -> bool {
    if cfg!(target_feature = "v5te") { is_owned_by_arm9() } else { is_owned_by_arm7() }
}

/// Changes the `GBA_*` bits in `mask` and returns the old timing. Without the slot, nothing
/// happens and the result is 0.
#[doc(alias = "gbacartSetTiming")]
pub fn set_timing(mask: u32, timing: u32) -> u32 {
    let _lock = STATE.lock();
    if is_open() { change_timing(mask & GBA_ALL_MASK, timing) } else { 0 }
}
