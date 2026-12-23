// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Facts about the console and the memory of the program.

use calico_hw::{mem::TRANSFER, shared_field};

pub use calico_abi::{sysclock::SYSTEM_CLOCK, system::*};
pub use calico_hw::start::{is_dsi_mode, take_heap};

/// Seconds since 1970 in the time zone of the console.
///
/// This stays 0 unless the ARM7 runs `rtc::sync_time`.
#[doc(alias("time", "gettimeofday"))]
pub fn unix_time() -> u32 {
    shared_field!(TRANSFER, unix_time).read()
}

/// Turns the 2D engines on with blank screens, takes the VRAM away from them, and enables the
/// VBlank interrupt.
#[cfg(target_feature = "v5te")]
#[doc(alias = "systemStartup")]
pub(crate) fn reset_video() {
    use crate::lcd;
    use calico_abi::{io::arm9::*, irq::IRQ_VBLANK, lcd::*, pm::arm9::*};
    use calico_hw::{irq, regs::*};

    let blocks = POWCNT_LCD | POWCNT_2D_GFX_A | POWCNT_2D_GFX_B | POWCNT_LCD_SWAP;
    REG_POWCNT.write(blocks as u16);

    // VCOUNT is writable, and writes to the display FIFO would be shown, so both are left out.
    REG_DISPSTAT.write(0);
    REG_DISPCNT_A.write(0);
    for offset in (io_bgxcnt(0)..IO_DISP_MMEM_FIFO).step_by(2) {
        gfx(0, offset).write(0);
    }
    REG_MASTER_BRIGHT_A.write(0);
    for offset in (IO_DISPCNT..IO_TVOUTCNT).step_by(2) {
        gfx(1, offset).write(0);
    }

    REG_VRAMCNT_ABCD.write(0);
    REG_VRAMCNT_EF.write(0);
    REG_VRAMCNT_G.write(0);
    REG_VRAMCNT_HI.write(0);

    if is_dsi_mode() {
        while u32::from(REG_DISPSTAT.read()) & DISPSTAT_LCD_READY_TWL == 0 {}
    }
    lcd::set_irq_mask(DISPSTAT_IE_ALL, DISPSTAT_IE_VBLANK);
    irq::enable(IRQ_VBLANK);
}
