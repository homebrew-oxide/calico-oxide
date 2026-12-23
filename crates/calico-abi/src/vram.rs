// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

pub const VRAM_ENABLE: u32 = 1 << 7;

#[doc(alias = "VRAM_MST")]
pub const fn vram_mst(x: u32) -> u32 {
    x & 7
}

#[doc(alias = "VRAM_OFFSET")]
pub const fn vram_offset(x: u32) -> u32 {
    (x & 3) << 3
}

#[doc(alias = "VRAM_CONFIG")]
pub const fn vram_config(mst: u32, off: u32) -> u32 {
    vram_mst(mst) | vram_offset(off) | VRAM_ENABLE
}
