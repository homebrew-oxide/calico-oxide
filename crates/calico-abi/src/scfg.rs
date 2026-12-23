// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
#[allow(unused_imports)]
use crate::sysclock::*;

pub const SCFG_MCINSREM_CLKDIV: u32 = 0x200;

pub const SCFG_MCINSREM_CLOCK: u32 = SYSTEM_CLOCK / SCFG_MCINSREM_CLKDIV;

pub const SCFG_ROM_MASK: u32 = 3 << 0;

pub const SCFG_ROM_BROM_PROT: u32 = 1 << 0;

pub const SCFG_ROM_MODE_TWL: u32 = 0 << 1;

pub const SCFG_ROM_MODE_NTR: u32 = 1 << 1;

pub const SCFG_ROM_A9MASK: u32 = SCFG_ROM_MASK;

pub const SCFG_ROM_A9BROM_PROT: u32 = SCFG_ROM_BROM_PROT;

pub const SCFG_ROM_A9MODE_TWL: u32 = SCFG_ROM_MODE_TWL;

pub const SCFG_ROM_A9MODE_NTR: u32 = SCFG_ROM_MODE_NTR;

/// arm9 rw, arm7 rw (per-cpu)
pub const SCFG_EXT_FIX_DMA: u32 = 1 << 0;

/// arm9 rw, arm7 ro
pub const SCFG_EXT_FIX_CARD: u32 = 1 << 7;

/// arm9 rw, arm7 rw (per-cpu)
pub const SCFG_EXT_TWL_IRQ: u32 = 1 << 8;

/// arm9 rw, arm7 ro
pub const SCFG_EXT_TWL_LCD: u32 = 1 << 12;

/// arm9 rw, arm7 ro
pub const SCFG_EXT_TWL_VRAM: u32 = 1 << 13;

/// arm9 rw, arm7 ro
pub const SCFG_EXT_RAM_MASK: u32 = 3 << 14;

pub const SCFG_EXT_RAM_4MB: u32 = 0 << 14;

pub const SCFG_EXT_RAM_16MB: u32 = 2 << 14;

pub const SCFG_EXT_RAM_32MB: u32 = 3 << 14;

/// arm9 rw, arm7 rw (per-cpu)
pub const SCFG_EXT_HAS_NDMA: u32 = 1 << 16;

/// arm9 ro, arm7 rw
pub const SCFG_EXT_HAS_CARD2: u32 = 1 << 24;

/// arm9 ro, arm7 rw
pub const SCFG_EXT_HAS_NWRAM: u32 = 1 << 25;

/// arm9 rw, arm7 rw (per-cpu)
pub const SCFG_EXT_HAS_SCFG: u32 = 1 << 31;

pub const SCFG_EXT7_FIX_SND_DMA: u32 = 1 << 1;

pub const SCFG_EXT7_FIX_SND: u32 = 1 << 2;

pub const SCFG_EXT7_TWL_SPI: u32 = 1 << 9;

pub const SCFG_EXT7_TWL_SND_DMA: u32 = 1 << 10;

pub const SCFG_EXT7_TWL_UNK11: u32 = 1 << 11;

pub const SCFG_EXT7_HAS_AES: u32 = 1 << 17;

pub const SCFG_EXT7_HAS_TMIO0: u32 = 1 << 18;

pub const SCFG_EXT7_HAS_TMIO1: u32 = 1 << 19;

pub const SCFG_EXT7_HAS_MICEX: u32 = 1 << 20;

pub const SCFG_EXT7_HAS_SNDEX: u32 = 1 << 21;

pub const SCFG_EXT7_HAS_I2C: u32 = 1 << 22;

pub const SCFG_EXT7_HAS_GPIO: u32 = 1 << 23;

pub const SCFG_EXT7_HAS_UNK28: u32 = 1 << 28;

pub const SCFG_EXT9_FIX_3D_GEO: u32 = 1 << 1;

pub const SCFG_EXT9_FIX_3D_REN: u32 = 1 << 2;

pub const SCFG_EXT9_FIX_2D: u32 = 1 << 3;

pub const SCFG_EXT9_FIX_DIV: u32 = 1 << 4;

pub const SCFG_EXT9_HAS_CAM: u32 = 1 << 17;

pub const SCFG_EXT9_HAS_DSP: u32 = 1 << 18;

pub const SCFG_MC_IS_EJECTED: u32 = 1 << 0;

pub const SCFG_MC_POWER_MASK: u32 = 3 << 2;

pub const SCFG_MC_POWER_OFF: u32 = 0 << 2;

pub const SCFG_MC_POWER_ON_REQ: u32 = 1 << 2;

pub const SCFG_MC_POWER_ON: u32 = 2 << 2;

pub const SCFG_MC_POWER_OFF_REQ: u32 = 3 << 2;

#[doc(alias = "MBK_SLOT_OWNER")]
pub const fn mbk_slot_owner(n: u32) -> u32 {
    n & 3
}

#[doc(alias = "MBK_SLOT_OFFSET")]
pub const fn mbk_slot_offset(n: u32) -> u32 {
    (n & 3) << 2
}

pub const MBK_SLOT_ENABLE: u32 = 1 << 7;

#[doc(alias = "MBK_MAP_START")]
pub const fn mbk_map_start(n: u32) -> u32 {
    (n & 0x1ff) << 3
}

#[doc(alias = "MBK_MAP_SIZE")]
pub const fn mbk_map_size(n: u32) -> u32 {
    (n & 3) << 12
}

#[doc(alias = "MBK_MAP_END")]
pub const fn mbk_map_end(n: u32) -> u32 {
    (n & 0x3ff) << 19
}

pub const MBK_MAP_GRANULARITY: u32 = 0x8000;

crate::c_enum! {
    pub enum MbkSlotOwner {
        Arm9 = 0,
        Arm7 = 1,
        /// only for WRAM_B/C
        Dsp = 2,
    }
}

crate::c_enum! {
    pub enum MbkMapSize {
        /// only for WRAM_B/C
        Kb32 = 0,
        Kb64 = 1,
        Kb128 = 2,
        Kb256 = 3,
    }
}

/// Values that only apply to the ARM7.
pub mod arm7 {
    #[allow(unused_imports)]
    use super::*;

    pub const SCFG_ROM_A7MASK: u32 = SCFG_ROM_MASK << 8;

    pub const SCFG_ROM_A7BROM_PROT: u32 = SCFG_ROM_BROM_PROT << 8;

    pub const SCFG_ROM_A7MODE_TWL: u32 = SCFG_ROM_MODE_TWL << 8;

    pub const SCFG_ROM_A7MODE_NTR: u32 = SCFG_ROM_MODE_NTR << 8;

    pub const SCFG_ROM_OTP_PROT: u32 = 1 << 10;

    pub const SCFG_CLK_TMIO0: u32 = 1 << 0;

    pub const SCFG_CLK_UNK1: u32 = 1 << 1;

    pub const SCFG_CLK_AES: u32 = 1 << 2;

    pub const SCFG_CLK_NWRAM: u32 = 1 << 7;

    pub const SCFG_CLK_CODEC: u32 = 1 << 8;
}

/// Values that only apply to the ARM9.
pub mod arm9 {
    #[allow(unused_imports)]
    use super::*;

    pub const SCFG_CLK_CPU_67MHz: u32 = 0 << 0;

    pub const SCFG_CLK_CPU_134MHz: u32 = 1 << 0;

    pub const SCFG_CLK_DSP: u32 = 1 << 1;

    pub const SCFG_CLK_CAM_IFACE: u32 = 1 << 2;

    /// read-only
    pub const SCFG_CLK_NWRAM: u32 = 1 << 7;

    pub const SCFG_CLK_CAM_EXT: u32 = 1 << 8;
}

/// Value of the card insertion and removal delay registers for a time in milliseconds.
#[doc(alias = "scfgCalcMcInsRem")]
pub const fn scfg_calc_mc_ins_rem(ms: u32) -> u16 {
    (SCFG_MCINSREM_CLOCK.wrapping_mul(ms).wrapping_add(500) / 1000) as u16
}

/// Value of a WRAM slot register.
#[doc(alias = "mbkMakeSlot")]
pub const fn mbk_make_slot(owner: MbkSlotOwner, offset: u32) -> u8 {
    (mbk_slot_owner(owner as u32) | mbk_slot_offset(offset) | MBK_SLOT_ENABLE) as u8
}

/// Value of a WRAM map register.
///
/// Addresses are multiples of [`MBK_MAP_GRANULARITY`], or of twice that for WRAM A.
#[doc(alias = "mbkMakeMapping")]
pub const fn mbk_make_mapping(start: u32, end: u32, size: MbkMapSize) -> u32 {
    let base = crate::mm::MM_TWLWRAM_MAP;
    mbk_map_start(start.wrapping_sub(base) / MBK_MAP_GRANULARITY)
        | mbk_map_size(size as u32)
        | mbk_map_end(end.wrapping_sub(base) / MBK_MAP_GRANULARITY)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wram_mappings() {
        assert_eq!(mbk_make_mapping(0x300_0000, 0x304_0000, MbkMapSize::Kb256), 0x0040_3000);
        assert_eq!(mbk_make_mapping(0x37c_0000, 0x380_0000, MbkMapSize::Kb256), 0x0800_37c0);
        assert_eq!(mbk_make_slot(MbkSlotOwner::Arm7, 3), 0x8d);
    }
}
