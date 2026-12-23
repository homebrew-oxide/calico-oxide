// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

/// `lcd` vertical blank interrupt
pub const IRQ_VBLANK: u32 = 1 << 0;

/// `lcd` horizontal blank interrupt
pub const IRQ_HBLANK: u32 = 1 << 1;

/// `lcd` VCount match interrupt
pub const IRQ_VCOUNT: u32 = 1 << 2;

/// `timer` channel 0 interrupt
pub const IRQ_TIMER0: u32 = 1 << 3;

/// `timer` channel 1 interrupt
pub const IRQ_TIMER1: u32 = 1 << 4;

/// `timer` channel 2 interrupt
pub const IRQ_TIMER2: u32 = 1 << 5;

/// `timer` channel 3 interrupt
pub const IRQ_TIMER3: u32 = 1 << 6;

/// `dma` channel 0 interrupt
pub const IRQ_DMA0: u32 = 1 << 8;

/// `dma` channel 1 interrupt
pub const IRQ_DMA1: u32 = 1 << 9;

/// `dma` channel 2 interrupt
pub const IRQ_DMA2: u32 = 1 << 10;

/// `dma` channel 3 interrupt
pub const IRQ_DMA3: u32 = 1 << 11;

/// `keypad` interrupt
pub const IRQ_KEYPAD: u32 = 1 << 12;

/// `gbacart` interrupt
pub const IRQ_SLOT2: u32 = 1 << 13;

/// `ntrcard` detect interrupt (DSi-only)
pub const IRQ_SLOT1_DET: u32 = 1 << 14;

/// `pxi` synchronization (ping) interrupt
pub const IRQ_PXI_SYNC: u32 = 1 << 16;

/// `pxi` send interrupt
pub const IRQ_PXI_SEND: u32 = 1 << 17;

/// `pxi` receive interrupt
pub const IRQ_PXI_RECV: u32 = 1 << 18;

/// `ntrcard` transfer interrupt
pub const IRQ_SLOT1_TX: u32 = 1 << 19;

/// `ntrcard` device interrupt
pub const IRQ_SLOT1_IREQ: u32 = 1 << 20;

/// `ndma` channel 0 interrupt
pub const IRQ_NDMA0: u32 = 1 << 28;

/// `ndma` channel 1 interrupt
pub const IRQ_NDMA1: u32 = 1 << 29;

/// `ndma` channel 2 interrupt
pub const IRQ_NDMA2: u32 = 1 << 30;

/// `ndma` channel 3 interrupt
pub const IRQ_NDMA3: u32 = 1 << 31;

/// `timer` channel `_x` interrupt
#[doc(alias = "IRQ_TIMER")]
pub const fn irq_timer(x: u32) -> u32 {
    1 << (3 + (x))
}

/// `dma` channel `_x` interrupt
#[doc(alias = "IRQ_DMA")]
pub const fn irq_dma(x: u32) -> u32 {
    1 << (8 + (x))
}

/// `ndma` channel `_x` interrupt
#[doc(alias = "IRQ_NDMA")]
pub const fn irq_ndma(x: u32) -> u32 {
    1 << (28 + (x))
}

/// Values that only apply to the ARM7.
pub mod arm7 {
    #[allow(unused_imports)]
    use super::*;

    pub const MK_IRQ_NUM_HANDLERS: u32 = 64;

    pub const IRQ_RTC: u32 = 1 << 7;

    pub const IRQ_HINGE: u32 = 1 << 22;

    pub const IRQ_SPI: u32 = 1 << 23;

    pub const IRQ_WIFI: u32 = 1 << 24;

    pub const IRQ2_HEADPHONE: u32 = 1 << 5;

    pub const IRQ2_MCU: u32 = 1 << 6;

    pub const IRQ2_TMIO0: u32 = 1 << 8;

    pub const IRQ2_TMIO0_SDIO: u32 = 1 << 9;

    pub const IRQ2_TMIO1: u32 = 1 << 10;

    pub const IRQ2_TMIO1_SDIO: u32 = 1 << 11;

    pub const IRQ2_AES: u32 = 1 << 12;

    pub const IRQ2_I2C: u32 = 1 << 13;

    pub const IRQ2_MICEX: u32 = 1 << 14;
}

/// Values that only apply to the ARM9.
pub mod arm9 {
    #[allow(unused_imports)]
    use super::*;

    pub const MK_IRQ_NUM_HANDLERS: u32 = 32;

    /// 3D Geometry Engine FIFO interrupt (ARM9-only)
    pub const IRQ_3DFIFO: u32 = 1 << 21;

    /// DSP interrupt (ARM9, DSi-only)
    pub const IRQ_DSP: u32 = 1 << 24;

    /// Camera interrupt (ARM9, DSi-only)
    pub const IRQ_CAM: u32 = 1 << 25;
}
