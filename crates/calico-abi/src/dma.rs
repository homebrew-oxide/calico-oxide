// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

#[doc(alias = "DMA_MODE_DST")]
pub const fn dma_mode_dst(x: u32) -> u32 {
    (x & 3) << 5
}

#[doc(alias = "DMA_MODE_SRC")]
pub const fn dma_mode_src(x: u32) -> u32 {
    (x & 3) << 7
}

pub const DMA_MODE_REPEAT: u32 = 1 << 9;

pub const DMA_UNIT_16: u32 = 0 << 10;

pub const DMA_UNIT_32: u32 = 1 << 10;

pub const DMA_IRQ_ENABLE: u32 = 1 << 14;

pub const DMA_START: u32 = 1 << 15;

crate::c_enum! {
    pub enum DmaMode {
        /// Increments the address after every word/halfword
        Increment = 0,
        /// Like DmaMode_Increment, but decrements instead
        Decrement = 1,
        /// Keeps the address fixed after every word/halfword
        Fixed = 2,
        /// Destination only: Like DmaMode_Increment, but reloads the original destination address after every complete transfer
        IncrReload = 3,
    }
}

/// Values that only apply to the ARM7.
pub mod arm7 {
    #[allow(unused_imports)]
    use super::*;

    /// 16 bits
    pub const DMA_WCOUNT_MASK: u32 = 0x00ffff;

    #[doc(alias = "DMA_TIMING")]
    pub const fn dma_timing(x: u32) -> u32 {
        (x & 3) << 12
    }

    crate::c_enum! {
        pub enum DmaTiming {
            /// Transfer starts immediately
            Immediate = 0,
            /// Transfer starts at VBlank
            VBlank = 1,
            /// Transfer is driven by DS gamecard
            Slot1 = 2,
            /// See DmaTiming_Mitsumi and DmaTiming_Slot2
            Special = 3,
        }
    }
    #[allow(non_upper_case_globals)]
    impl DmaTiming {
        /// DMA0 & DMA2 only: Transfer is driven by Mitsumi wireless
        pub const Mitsumi: Self = Self::Special;
        /// DMA1 & DMA3 only: Transfer is driven by GBA cart
        pub const Slot2: Self = Self::Special;
    }
}

/// Values that only apply to the ARM9.
pub mod arm9 {
    #[allow(unused_imports)]
    use super::*;

    /// 21 bits
    pub const DMA_WCOUNT_MASK: u32 = 0x1fffff;

    #[doc(alias = "DMA_TIMING")]
    pub const fn dma_timing(x: u32) -> u32 {
        (x & 7) << 11
    }

    crate::c_enum! {
        pub enum DmaTiming {
            /// Transfer starts immediately
            Immediate = 0,
            /// Transfer starts at VBlank
            VBlank = 1,
            /// Transfer starts at HBlank
            HBlank = 2,
            /// Transfer is synchronized with the start of the display
            DispStart = 3,
            /// Transfer is used to support main memory display
            MemDisp = 4,
            /// Transfer is driven by DS gamecard
            Slot1 = 5,
            /// Transfer is driven by GBA cart
            Slot2 = 6,
            /// Transfer is driven by 3D geometry command FIFO
            Fifo3d = 7,
        }
    }
}
