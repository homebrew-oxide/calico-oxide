// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

pub const KEYCNT_IRQ_ENABLE: u32 = 1 << 14;

pub const KEYCNT_IRQ_OR: u32 = 0 << 15;

pub const KEYCNT_IRQ_AND: u32 = 1 << 15;

pub const KEY_A: u32 = 1 << 0;

pub const KEY_B: u32 = 1 << 1;

pub const KEY_SELECT: u32 = 1 << 2;

pub const KEY_START: u32 = 1 << 3;

pub const KEY_RIGHT: u32 = 1 << 4;

pub const KEY_LEFT: u32 = 1 << 5;

pub const KEY_UP: u32 = 1 << 6;

pub const KEY_DOWN: u32 = 1 << 7;

pub const KEY_R: u32 = 1 << 8;

pub const KEY_L: u32 = 1 << 9;

pub const KEY_MASK: u32 = 0x03ff;

pub const KEY_X: u32 = 1 << 10;

pub const KEY_Y: u32 = 1 << 11;

pub const KEY_HINGE: u32 = 1 << 12;

pub const KEY_DEBUG: u32 = 1 << 13;

pub const KEY_MASK_EXT: u32 = 0x3c00;
