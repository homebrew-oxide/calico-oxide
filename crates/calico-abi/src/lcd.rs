// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

/// Width of the LCD in pixels
pub const LCD_WIDTH: u32 = 256;

/// Height of the LCD in pixels
pub const LCD_HEIGHT: u32 = 192;

pub const DISPSTAT_IF_VBLANK: u32 = 1 << 0;

pub const DISPSTAT_IF_HBLANK: u32 = 1 << 1;

pub const DISPSTAT_IF_VCOUNT: u32 = 1 << 2;

pub const DISPSTAT_IE_VBLANK: u32 = 1 << 3;

pub const DISPSTAT_IE_HBLANK: u32 = 1 << 4;

pub const DISPSTAT_IE_VCOUNT: u32 = 1 << 5;

pub const DISPSTAT_IE_ALL: u32 = 7 << 3;

pub const DISPSTAT_LCD_READY_TWL: u32 = 1 << 6;

pub const DISPSTAT_LYC_MASK: u32 = 0x1ff << 7;

/// Compare value for the scanline interrupt.
#[doc(alias("DISPSTAT_LYC", "_lcdCalcLyc"))]
pub const fn dispstat_lyc(line: u32) -> u32 {
    (line & 0xff) << 8 | (line >> 8 & 1) << 7
}
