// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Timing of the LCDs.

#[cfg(calico_gba)]
use calico_abi::gba::lcd::*;
#[cfg(not(calico_gba))]
use calico_abi::lcd::*;
use calico_hw::{cpu::IrqGuard, regs::*};

#[cfg(calico_gba)]
pub use calico_abi::gba::lcd::{LCD_HEIGHT, LCD_WIDTH};
#[cfg(not(calico_gba))]
pub use calico_abi::lcd::{LCD_HEIGHT, LCD_WIDTH};

/// Changes which events raise interrupts, as `DISPSTAT_IE_*` bits.
#[doc(alias = "lcdSetIrqMask")]
pub fn set_irq_mask(mask: u32, value: u32) {
    let mask = mask & DISPSTAT_IE_ALL;
    let _guard = IrqGuard::new();
    REG_DISPSTAT.modify(|v| v & !(mask as u16) | (value & mask) as u16);
}

#[doc(alias = "lcdSetVBlankIrq")]
pub fn set_vblank_irq(enable: bool) {
    set_irq_mask(DISPSTAT_IE_VBLANK, if enable { DISPSTAT_IE_VBLANK } else { 0 });
}

#[doc(alias = "lcdSetHBlankIrq")]
pub fn set_hblank_irq(enable: bool) {
    set_irq_mask(DISPSTAT_IE_HBLANK, if enable { DISPSTAT_IE_HBLANK } else { 0 });
}

/// Sets the line that raises the VCOUNT interrupt, or switches that interrupt off.
#[doc(alias = "lcdSetVCountCompare")]
pub fn set_vcount_compare(line: Option<u32>) {
    let new = line.map_or(0, |line| DISPSTAT_IE_VCOUNT | dispstat_lyc(line));
    let _guard = IrqGuard::new();
    REG_DISPSTAT.modify(|v| v & !((DISPSTAT_IE_VCOUNT | DISPSTAT_LYC_MASK) as u16) | new as u16);
}

/// Whether the current line is the one set by [`set_vcount_compare`].
#[doc(alias = "lcdInVCountMatch")]
pub fn in_vcount_match() -> bool {
    u32::from(REG_DISPSTAT.read()) & DISPSTAT_IF_VCOUNT != 0
}

/// Line that is drawn right now, including the invisible ones.
#[doc(alias = "lcdGetVCount")]
pub fn vcount() -> u16 {
    REG_VCOUNT.read()
}

#[doc(alias = "lcdInVBlank")]
pub fn in_vblank() -> bool {
    u32::from(REG_DISPSTAT.read()) & DISPSTAT_IF_VBLANK != 0
}

#[doc(alias = "lcdInHBlank")]
pub fn in_hblank() -> bool {
    u32::from(REG_DISPSTAT.read()) & DISPSTAT_IF_HBLANK != 0
}
