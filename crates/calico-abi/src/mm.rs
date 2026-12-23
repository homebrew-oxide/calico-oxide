// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

/// 16-bit bus
pub const MM_MAINRAM: u32 = 0x2000000;

/// 4mb
pub const MM_MAINRAM_SZ_NTR: u32 = 0x400000;

/// 8mb
pub const MM_MAINRAM_SZ_DBG: u32 = 0x800000;

/// 16mb
pub const MM_MAINRAM_SZ_TWL: u32 = 0x1000000;

pub const MM_TWLWRAM_MAP: u32 = 0x3000000;

/// 256kb
pub const MM_TWLWRAM_BANK_SZ: u32 = 0x40000;

/// 64kb
pub const MM_TWLWRAM_SLOT_A_SZ: u32 = 0x10000;

/// 32kb
pub const MM_TWLWRAM_SLOT_B_SZ: u32 = 0x8000;

/// 32kb
pub const MM_TWLWRAM_SLOT_C_SZ: u32 = 0x8000;

/// 32-bit bus
pub const MM_IO: u32 = 0x4000000;

/// 16-bit bus
pub const MM_VRAM: u32 = 0x6000000;

/// 16-bit bus
pub const MM_CARTROM: u32 = 0x8000000;

/// 32mb
pub const MM_CARTROM_SZ: u32 = 0x2000000;

/// 8-bit bus
pub const MM_CARTRAM: u32 = 0xa000000;

/// 64kb
pub const MM_CARTRAM_SZ: u32 = 0x10000;

/// 16-bit bus
pub const MM_MAINRAM2_TWL: u32 = 0xc000000;

/// 16mb
pub const MM_MAINRAM2_TWL_SZ: u32 = 0x1000000;

/// 32mb
pub const MM_MAINRAM2_TWL_SZ_DBG: u32 = 0x2000000;

/// Values that only apply to the ARM7.
pub mod arm7 {
    #[allow(unused_imports)]
    use super::*;

    /// 32-bit bus
    pub const MM_BIOS: u32 = 0x0000000;

    /// 16kb
    pub const MM_BIOS_SZ_NTR: u32 = 0x4000;

    /// 64kb
    pub const MM_BIOS_SZ_TWL: u32 = 0x10000;

    /// 32-bit bus
    pub const MM_A7WRAM: u32 = 0x37f8000;

    /// 96kb
    pub const MM_A7WRAM_SZ: u32 = 0x18000;

    /// 256kb
    pub const MM_VRAM_SZ_MAX: u32 = 0x40000;
}

/// Values that only apply to the ARM9.
pub mod arm9 {
    #[allow(unused_imports)]
    use super::*;

    /// ITCM
    pub const MM_VECTORS: u32 = 0x0000000;

    /// 32 bytes
    pub const MM_VECTORS_SZ: u32 = 0x20;

    /// ITCM
    pub const MM_ITCM: u32 = 0x1ff8000;

    /// 32kb
    pub const MM_ITCM_SZ: u32 = 0x8000;

    /// DTCM
    pub const MM_DTCM: u32 = 0x2ff0000;

    /// 16kb
    pub const MM_DTCM_SZ: u32 = 0x4000;

    /// 16-bit bus
    pub const MM_PALRAM: u32 = 0x5000000;

    /// 2kb
    pub const MM_PALRAM_SZ: u32 = 0x800;

    pub const MM_VRAM_BG_A: u32 = MM_VRAM;

    pub const MM_VRAM_BG_B: u32 = MM_VRAM + 0x200000;

    pub const MM_VRAM_OBJ_A: u32 = MM_VRAM + 0x400000;

    pub const MM_VRAM_OBJ_B: u32 = MM_VRAM + 0x600000;

    pub const MM_VRAM_A: u32 = MM_VRAM + 0x800000;

    /// 128kb
    pub const MM_VRAM_A_SZ: u32 = 0x20000;

    pub const MM_VRAM_B: u32 = MM_VRAM + 0x820000;

    /// 128kb
    pub const MM_VRAM_B_SZ: u32 = 0x20000;

    pub const MM_VRAM_C: u32 = MM_VRAM + 0x840000;

    /// 128kb
    pub const MM_VRAM_C_SZ: u32 = 0x20000;

    pub const MM_VRAM_D: u32 = MM_VRAM + 0x860000;

    /// 128kb
    pub const MM_VRAM_D_SZ: u32 = 0x20000;

    pub const MM_VRAM_E: u32 = MM_VRAM + 0x880000;

    /// 64kb
    pub const MM_VRAM_E_SZ: u32 = 0x10000;

    pub const MM_VRAM_F: u32 = MM_VRAM + 0x890000;

    /// 16kb
    pub const MM_VRAM_F_SZ: u32 = 0x4000;

    pub const MM_VRAM_G: u32 = MM_VRAM + 0x894000;

    /// 16kb
    pub const MM_VRAM_G_SZ: u32 = 0x4000;

    pub const MM_VRAM_H: u32 = MM_VRAM + 0x898000;

    /// 32kb
    pub const MM_VRAM_H_SZ: u32 = 0x8000;

    pub const MM_VRAM_I: u32 = MM_VRAM + 0x8a0000;

    /// 16kb
    pub const MM_VRAM_I_SZ: u32 = 0x4000;

    /// 32-bit bus
    pub const MM_OBJRAM: u32 = 0x7000000;

    /// 2kb
    pub const MM_OBJRAM_SZ: u32 = 0x800;

    /// 32-bit bus
    pub const MM_BIOS: u32 = 0xffff0000;

    /// 4kb
    pub const MM_BIOS_SZ_NTR: u32 = 0x1000;

    /// 64kb
    pub const MM_BIOS_SZ_TWL: u32 = 0x10000;
}
