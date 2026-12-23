// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

pub const GBA_WAIT_SRAM_MASK: u32 = 3 << 0;

pub const GBA_WAIT_SRAM_10: u32 = 0 << 0;

pub const GBA_WAIT_SRAM_8: u32 = 1 << 0;

pub const GBA_WAIT_SRAM_6: u32 = 2 << 0;

pub const GBA_WAIT_SRAM_18: u32 = 3 << 0;

pub const GBA_WAIT_ROM_N_MASK: u32 = 3 << 2;

pub const GBA_WAIT_ROM_N_10: u32 = 0 << 2;

pub const GBA_WAIT_ROM_N_8: u32 = 1 << 2;

pub const GBA_WAIT_ROM_N_6: u32 = 2 << 2;

pub const GBA_WAIT_ROM_N_18: u32 = 3 << 2;

pub const GBA_WAIT_ROM_S_MASK: u32 = 1 << 4;

pub const GBA_WAIT_ROM_S_6: u32 = 0 << 4;

pub const GBA_WAIT_ROM_S_4: u32 = 1 << 4;

pub const GBA_WAIT_ROM_MASK: u32 = GBA_WAIT_ROM_N_MASK | GBA_WAIT_ROM_S_MASK;

pub const GBA_PHI_MASK: u32 = 3 << 5;

pub const GBA_PHI_LOW: u32 = 0 << 5;

pub const GBA_PHI_4_19: u32 = 1 << 5;

pub const GBA_PHI_8_38: u32 = 2 << 5;

pub const GBA_PHI_16_76: u32 = 3 << 5;

pub const GBA_ALL_MASK: u32 = GBA_WAIT_SRAM_MASK | GBA_WAIT_ROM_MASK | GBA_PHI_MASK;
