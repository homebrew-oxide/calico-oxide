// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
use crate::ffs;

#[doc(alias = "NDMA_G_RR_CYCLES")]
pub const fn ndma_g_rr_cycles(x: u32) -> u32 {
    (ffs(x) & 0xf) << 16
}

pub const NDMA_G_FIXED_PRIO: u32 = 0 << 31;

pub const NDMA_G_ROUND_ROBIN: u32 = 1 << 31;

pub const NDMA_B_PRESCALER_1: u32 = 0 << 16;

pub const NDMA_B_PRESCALER_4: u32 = 1 << 16;

pub const NDMA_B_PRESCALER_16: u32 = 2 << 16;

pub const NDMA_B_PRESCALER_64: u32 = 3 << 16;

#[doc(alias = "NDMA_DST_MODE")]
pub const fn ndma_dst_mode(x: u32) -> u32 {
    (x & 3) << 10
}

pub const NDMA_DST_RELOAD: u32 = 1 << 12;

#[doc(alias = "NDMA_SRC_MODE")]
pub const fn ndma_src_mode(x: u32) -> u32 {
    (x & 3) << 13
}

pub const NDMA_SRC_RELOAD: u32 = 1 << 15;

#[doc(alias = "NDMA_BLK_WORDS")]
pub const fn ndma_blk_words(x: u32) -> u32 {
    ((ffs(x) - 1) & 0xf) << 16
}

#[doc(alias = "NDMA_TIMING")]
pub const fn ndma_timing(x: u32) -> u32 {
    (x & 0xf) << 24
}

#[doc(alias = "NDMA_TX_MODE")]
pub const fn ndma_tx_mode(x: u32) -> u32 {
    (x & 3) << 28
}

pub const NDMA_IRQ_ENABLE: u32 = 1 << 30;

pub const NDMA_START: u32 = 1 << 31;

crate::c_enum! {
    pub enum NdmaMode {
        /// Increments the address after every word
        Increment = 0,
        /// Like NdmaMode_Increment, but decrements instead
        Decrement = 1,
        /// Keeps the address fixed after every word
        Fixed = 2,
        /// Source only: Uses the value of REG_NDMAxFDATA instead as source data
        FillData = 3,
    }
}

crate::c_enum! {
    pub enum NdmaTxMode {
        /// Transfer is synchronized according to `NdmaTiming`. NDMA performs multiple transfers (of size REG_NDMAxWCNT) until reaching the total size (REG_NDMAxTCNT). The last transfer may be smaller
        Timing = 0,
        /// Transfer starts immediately. NDMA only performs a single transfer (of size REG_NDMAxWCNT)
        Immediate = 1,
        /// Like NdmaTxMode_Timing, but with an indefinite number of transfers (of size REG_NDMAxWCNT)
        TimingRepeat = 2,
    }
}

/// Values that only apply to the ARM7.
pub mod arm7 {
    #[allow(unused_imports)]
    use super::*;

    crate::c_enum! {
        pub enum NdmaTiming {
            /// Transfer is driven by `timer` channel 0
            Timer0 = 0,
            /// Transfer is driven by `timer` channel 1
            Timer1 = 1,
            /// Transfer is driven by `timer` channel 2
            Timer2 = 2,
            /// Transfer is driven by `timer` channel 3
            Timer3 = 3,
            /// Transfer is driven by DS gamecard
            Slot1 = 4,
            /// Like NdmaTiming_Slot1, but for the second DS gamecard slot (DSi prototype)
            Slot1_2 = 5,
            /// Transfer starts at VBlank
            VBlank = 6,
            /// Transfer is driven by Mitsumi wireless
            Mitsumi = 7,
            /// Transfer is driven by TMIO0 FIFO (connected to SD/eMMC)
            Tmio0 = 8,
            /// Transfer is driven by TMIO1 FIFO (connected to Atheros wireless)
            Tmio1 = 9,
            /// Transfer is driven by the AES write FIFO
            AesWrFifo = 0xa,
            /// Transfer is driven by the AES read FIFO
            AesRdFifo = 0xb,
            /// Transfer is driven by the microphone FIFO
            MicData = 0xc,
        }
    }
}

/// Values that only apply to the ARM9.
pub mod arm9 {
    #[allow(unused_imports)]
    use super::*;

    crate::c_enum! {
        pub enum NdmaTiming {
            /// Transfer is driven by `timer` channel 0
            Timer0 = 0,
            /// Transfer is driven by `timer` channel 1
            Timer1 = 1,
            /// Transfer is driven by `timer` channel 2
            Timer2 = 2,
            /// Transfer is driven by `timer` channel 3
            Timer3 = 3,
            /// Transfer is driven by DS gamecard
            Slot1 = 4,
            /// Like NdmaTiming_Slot1, but for the second DS gamecard slot (DSi prototype)
            Slot1_2 = 5,
            /// Transfer starts at VBlank
            VBlank = 6,
            /// Transfer starts at HBlank
            HBlank = 7,
            /// Transfer is synchronized with the start of the display
            DispStart = 8,
            /// Transfer is used to support main memory display
            MemDisp = 9,
            /// Transfer is driven by 3D geometry command FIFO
            Fifo3d = 0xa,
            /// Transfer is driven by the cameras
            Camera = 0xb,
        }
    }
}

/// Value for the block interval register. `prescaler` is one of the `NDMA_B_PRESCALER_*` values.
///
/// The base clock is only divided correctly for the prescalers 1 and 16, like upstream.
#[doc(alias = "ndmaCalcBlockTimer")]
pub const fn ndma_calc_block_timer(prescaler: u32, freq: u32) -> u32 {
    let base = crate::sysclock::SYSTEM_CLOCK >> ((prescaler >> 16 & 2) * 2);
    let interval = (base + freq / 2) / freq;
    let interval = if interval < 1 {
        1
    } else if interval > 0xffff {
        0xffff
    } else {
        interval
    };
    interval | prescaler
}
