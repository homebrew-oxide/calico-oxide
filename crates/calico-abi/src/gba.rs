// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Constants and layouts of the Game Boy Advance, where they differ from the DS.

/// Memory map.
pub mod mm {
    /// 32-bit bus
    pub const MM_BIOS: u32 = 0x0000000;
    /// 16kb
    pub const MM_BIOS_SZ: u32 = 0x4000;
    /// 16-bit bus
    pub const MM_EWRAM: u32 = 0x2000000;
    /// 256kb
    pub const MM_EWRAM_SZ: u32 = 0x40000;
    /// 32-bit bus
    pub const MM_IWRAM: u32 = 0x3000000;
    /// 32kb
    pub const MM_IWRAM_SZ: u32 = 0x8000;
    /// 32-bit bus
    pub const MM_IO: u32 = 0x4000000;
    /// 1kb
    pub const MM_IO_SZ: u32 = 0x400;
    /// 16-bit bus
    pub const MM_PALRAM: u32 = 0x5000000;
    /// 1kb
    pub const MM_PALRAM_SZ: u32 = 0x400;
    /// 16-bit bus
    pub const MM_VRAM: u32 = 0x6000000;
    /// 96kb
    pub const MM_VRAM_SZ: u32 = 0x18000;
    /// 32-bit bus
    pub const MM_OBJRAM: u32 = 0x7000000;
    /// 1kb
    pub const MM_OBJRAM_SZ: u32 = 0x400;
    /// 16-bit bus
    pub const MM_CARTROM0: u32 = 0x8000000;
    /// 32mb
    pub const MM_CARTROM0_SZ: u32 = 0x2000000;
    /// 16-bit bus
    pub const MM_CARTROM1: u32 = 0xa000000;
    /// 32mb
    pub const MM_CARTROM1_SZ: u32 = 0x2000000;
    /// 16-bit bus
    pub const MM_CARTROM2: u32 = 0xc000000;
    /// 32mb
    pub const MM_CARTROM2_SZ: u32 = 0x2000000;
    /// 8-bit bus
    pub const MM_CARTRAM: u32 = 0xe000000;
    /// 64kb
    pub const MM_CARTRAM_SZ: u32 = 0x10000;
}

/// Offsets of the registers.
pub mod io {
    pub const IO_DISPCNT: u32 = 0x000;
    pub const IO_DISPSTAT: u32 = 0x004;
    pub const IO_VCOUNT: u32 = 0x006;
    pub const IO_BG0CNT: u32 = 0x008;
    pub const IO_BG1CNT: u32 = 0x00a;
    pub const IO_BG2CNT: u32 = 0x00c;
    pub const IO_BG3CNT: u32 = 0x00e;
    pub const IO_BG0HOFS: u32 = 0x010;
    pub const IO_BG0VOFS: u32 = 0x012;
    pub const IO_BG1HOFS: u32 = 0x014;
    pub const IO_BG1VOFS: u32 = 0x016;
    pub const IO_BG2HOFS: u32 = 0x018;
    pub const IO_BG2VOFS: u32 = 0x01a;
    pub const IO_BG3HOFS: u32 = 0x01c;
    pub const IO_BG3VOFS: u32 = 0x01e;
    pub const IO_BG2PA: u32 = 0x020;
    pub const IO_BG2PB: u32 = 0x022;
    pub const IO_BG2PC: u32 = 0x024;
    pub const IO_BG2PD: u32 = 0x026;
    pub const IO_BG2X: u32 = 0x028;
    pub const IO_BG2Y: u32 = 0x02c;
    pub const IO_BG3PA: u32 = 0x030;
    pub const IO_BG3PB: u32 = 0x032;
    pub const IO_BG3PC: u32 = 0x034;
    pub const IO_BG3PD: u32 = 0x036;
    pub const IO_BG3X: u32 = 0x038;
    pub const IO_BG3Y: u32 = 0x03c;
    pub const IO_WIN0H: u32 = 0x040;
    pub const IO_WIN1H: u32 = 0x042;
    pub const IO_WIN0V: u32 = 0x044;
    pub const IO_WIN1V: u32 = 0x046;
    pub const IO_WININ: u32 = 0x048;
    pub const IO_WINOUT: u32 = 0x04a;
    pub const IO_MOSAIC: u32 = 0x04c;
    pub const IO_BLDCNT: u32 = 0x050;
    pub const IO_BLDALPHA: u32 = 0x052;
    pub const IO_BLDY: u32 = 0x054;
    pub const IO_KEYINPUT: u32 = 0x130;
    pub const IO_KEYCNT: u32 = 0x132;
    pub const IO_IE: u32 = 0x200;
    pub const IO_IF: u32 = 0x202;
    pub const IO_WAITCNT: u32 = 0x204;
    pub const IO_IME: u32 = 0x208;

    pub use crate::io::{io_dmaxcnt, io_dmaxdad, io_dmaxsad, io_tmxcnt};

    #[doc(alias = "IO_BGxCNT")]
    pub const fn io_bgxcnt(x: u32) -> u32 {
        IO_BG0CNT + (IO_BG1CNT - IO_BG0CNT) * x
    }

    #[doc(alias = "IO_BGxHOFS")]
    pub const fn io_bgxhofs(x: u32) -> u32 {
        IO_BG0HOFS + (IO_BG1HOFS - IO_BG0HOFS) * x
    }

    #[doc(alias = "IO_BGxVOFS")]
    pub const fn io_bgxvofs(x: u32) -> u32 {
        IO_BG0VOFS + (IO_BG1VOFS - IO_BG0VOFS) * x
    }

    #[doc(alias = "IO_WINxH")]
    pub const fn io_winxh(x: u32) -> u32 {
        IO_WIN0H + (IO_WIN1H - IO_WIN0H) * x
    }

    #[doc(alias = "IO_WINxV")]
    pub const fn io_winxv(x: u32) -> u32 {
        IO_WIN0V + (IO_WIN1V - IO_WIN0V) * x
    }
}

/// Bits of the interrupt controller.
pub mod irq {
    pub const IRQ_VBLANK: u32 = 1 << 0;
    pub const IRQ_HBLANK: u32 = 1 << 1;
    pub const IRQ_VCOUNT: u32 = 1 << 2;
    pub const IRQ_TIMER0: u32 = 1 << 3;
    pub const IRQ_TIMER1: u32 = 1 << 4;
    pub const IRQ_TIMER2: u32 = 1 << 5;
    pub const IRQ_TIMER3: u32 = 1 << 6;
    pub const IRQ_SERIAL: u32 = 1 << 7;
    pub const IRQ_DMA0: u32 = 1 << 8;
    pub const IRQ_DMA1: u32 = 1 << 9;
    pub const IRQ_DMA2: u32 = 1 << 10;
    pub const IRQ_DMA3: u32 = 1 << 11;
    pub const IRQ_KEYPAD: u32 = 1 << 12;
    pub const IRQ_CART: u32 = 1 << 13;
    pub const MK_IRQ_NUM_HANDLERS: u32 = 16;

    pub use crate::irq::{irq_dma, irq_timer};
}

/// Timing of the LCD.
pub mod lcd {
    pub use crate::lcd::{
        DISPSTAT_IE_ALL, DISPSTAT_IE_HBLANK, DISPSTAT_IE_VBLANK, DISPSTAT_IE_VCOUNT,
        DISPSTAT_IF_HBLANK, DISPSTAT_IF_VBLANK, DISPSTAT_IF_VCOUNT,
    };

    /// Width of the LCD in pixels
    pub const LCD_WIDTH: u32 = 240;
    /// Height of the LCD in pixels
    pub const LCD_HEIGHT: u32 = 160;
    pub const DISPSTAT_LYC_MASK: u32 = 0xff << 8;

    /// Compare value for the scanline interrupt.
    #[doc(alias = "DISPSTAT_LYC")]
    pub const fn dispstat_lyc(line: u32) -> u32 {
        (line & 0xff) << 8
    }
}

/// DMA channels.
pub mod dma {
    pub use crate::dma::{
        arm7::{DMA_WCOUNT_MASK, dma_timing},
        *,
    };

    /// Lets the cartridge request each unit. Only for channel 3.
    pub const DMA_CART_DREQ: u32 = 1 << 11;

    crate::c_enum! {
        pub enum DmaTiming {
            /// Transfer starts immediately
            Immediate = 0,
            /// Transfer starts at VBlank
            VBlank = 1,
            /// Transfer starts at HBlank
            HBlank = 2,
            /// See DmaTiming_Sound and DmaTiming_DispStart
            Special = 3,
        }
    }
    #[allow(non_upper_case_globals)]
    impl DmaTiming {
        /// DMA1 & DMA2 only: Transfer is driven by sound FIFO
        pub const Sound: Self = Self::Special;
        /// DMA3 only: Transfer is synchronized with the start of the display
        pub const DispStart: Self = Self::Special;
    }
}

/// Arguments of BIOS calls.
pub mod bios {
    pub use crate::bios::{
        SVC_SET_FIXED, SVC_SET_UNIT_16, SVC_SET_UNIT_32, svc_set_size_16, svc_set_size_32,
    };

    pub const SVC_CLEAR_EWRAM: u32 = 1 << 0;
    pub const SVC_CLEAR_IWRAM: u32 = 1 << 1;
    pub const SVC_CLEAR_PALRAM: u32 = 1 << 2;
    pub const SVC_CLEAR_VRAM: u32 = 1 << 3;
    pub const SVC_CLEAR_OBJRAM: u32 = 1 << 4;
    pub const SVC_CLEAR_SERIAL: u32 = 1 << 5;
    pub const SVC_CLEAR_SOUND: u32 = 1 << 6;
    pub const SVC_CLEAR_IO: u32 = 1 << 7;
    /// Parameters for svcCpuSet/svcCpuFastSet (FastSet only supports 32-bit mode)
    pub const SVC_CLEAR_ALL: u32 = 0xff;

    /// Scale and rotation. The scale has 8 fractional bits, and 0x10000 is a full turn.
    #[doc(alias = "SvcAffineParams")]
    #[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
    #[repr(C)]
    pub struct AffineParams {
        pub scale_x: i16,
        pub scale_y: i16,
        pub angle: u16,
    }
    const _: () = assert!(size_of::<AffineParams>() == 6);

    /// Matrix with 8 fractional bits.
    #[doc(alias = "SvcAffineData")]
    #[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
    #[repr(C)]
    pub struct AffineData {
        pub pa: i16,
        pub pb: i16,
        pub pc: i16,
        pub pd: i16,
    }
    const _: () = assert!(size_of::<AffineData>() == 8);

    #[doc(alias = "SvcBgAffineParams")]
    #[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
    #[repr(C)]
    pub struct BgAffineParams {
        /// Point of the background that appears at the center, with 8 fractional bits.
        pub orig_center_x: i32,
        pub orig_center_y: i32,
        /// Center on the screen in pixels.
        pub center_x: i16,
        pub center_y: i16,
        pub params: AffineParams,
    }
    const _: () = assert!(size_of::<BgAffineParams>() == 20);

    /// Values for the registers of a background, from `BGxPA` to `BGxY`.
    #[doc(alias = "SvcBgAffineData")]
    #[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
    #[repr(C)]
    pub struct BgAffineData {
        pub data: AffineData,
        pub start_x: i32,
        pub start_y: i32,
    }
    const _: () = assert!(size_of::<BgAffineData>() == 16);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexed_registers() {
        assert_eq!(io::io_bgxcnt(3), io::IO_BG3CNT);
        assert_eq!(io::io_bgxhofs(2), io::IO_BG2HOFS);
        assert_eq!(io::io_bgxvofs(3), io::IO_BG3VOFS);
        assert_eq!((io::io_winxh(1), io::io_winxv(1)), (io::IO_WIN1H, io::IO_WIN1V));
        assert_eq!(irq::irq_timer(3), irq::IRQ_TIMER3);
        assert_eq!(irq::irq_dma(3), irq::IRQ_DMA3);
    }

    #[test]
    fn line_compare_has_eight_bits() {
        assert_eq!(lcd::dispstat_lyc(160), 0xa000);
        assert_eq!(lcd::dispstat_lyc(0x1ff) & !lcd::DISPSTAT_LYC_MASK, 0);
    }
}
