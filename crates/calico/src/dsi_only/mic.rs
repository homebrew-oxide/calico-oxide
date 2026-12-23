// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

use crate::mic::{DMA_CHANNEL, finish_buffer, start_micex};
use calico_abi::{irq::IRQ_NDMA0, mic::MICEX_CNT_FIFO_EMPTY, ndma::NDMA_START};
use calico_hw::{irq, ndma, regs::*};

pub fn read_sample() -> Option<u16> {
    if u32::from(REG_MICEX_CNT.read()) & MICEX_CNT_FIFO_EMPTY != 0 {
        return None;
    }
    let sample = REG_MICEX_DATA.read() as u16;
    REG_MICEX_CNT.write(0);
    start_micex(0, 0);
    Some(sample)
}

pub fn on_dma() {
    match finish_buffer() {
        0 => {
            irq::disable(IRQ_NDMA0);
            REG_MICEX_CNT.write(0);
        }
        // SAFETY: the ARM9 reserved the buffer for recordings, and the size stays the same.
        #[allow(unsafe_code)]
        next => unsafe {
            ndma::dest(DMA_CHANNEL).write(next);
            ndma::control(DMA_CHANNEL).modify(|v| v | NDMA_START);
        },
    }
}
