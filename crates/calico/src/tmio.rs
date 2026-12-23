// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! SD host controllers of the DSi.

use crate::{dsi_only::tmio::controller, thread};

pub use calico_dev::tmio::{Data, Error, Host, Port, Response, decode_tran_speed, select_clock};

/// SD host controller. In DS mode, everything fails.
#[doc(alias = "TmioCtl")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tmio {
    /// Drives the SD card slot (port 0) and the internal memory (port 1).
    Sdmc,
    /// Drives the wireless hardware.
    Sdio,
}

impl Tmio {
    /// Resets the controller and starts to serve its interrupts. Returns `false` if the program
    /// has no access to it.
    #[doc(alias = "tmioInit")]
    pub fn init(self) -> bool {
        init(self)
    }

    /// Sets the function that runs in interrupt mode when a card is inserted (`true`) or removed.
    #[doc(alias("tmioSetPortInsRemHandler", "TmioInsRemHandler"))]
    pub fn set_insert_handler(self, handler: Option<fn(bool)>) {
        set_insert_handler(self, handler)
    }

    /// Sets the function that runs in interrupt mode when the card raises its interrupt.
    ///
    /// The interrupt stays off until [`Self::ack_card_irq`].
    #[doc(alias("tmioSetPortCardIrqHandler", "TmioCardIrqHandler"))]
    pub fn set_card_irq_handler(self, handler: Option<fn()>) {
        set_card_irq_handler(self, handler)
    }

    /// Allows the next interrupt of the card.
    #[doc(alias = "tmioAckPortCardIrq")]
    pub fn ack_card_irq(self) {
        ack_card_irq(self)
    }
}

/// Uses DMA for aligned buffers with blocks of at least 128 bytes, and the processor otherwise.
impl Host for Tmio {
    #[doc(alias = "tmioTransact")]
    fn transact(&self, port: Port, cmd: u32, arg: u32, data: Data<'_>) -> Result<Response, Error> {
        transact(*self, port, cmd, arg, data)
    }

    fn sleep_us(&self, us: u32) {
        thread::sleep_us(us);
    }
}

dsi_gates! {
    fn init(tmio: Tmio) -> bool {
        controller(tmio).init()
    } else { false }

    fn set_insert_handler(tmio: Tmio, handler: Option<fn(bool)>) {
        controller(tmio).set_insert_handler(handler)
    } else {}

    fn set_card_irq_handler(tmio: Tmio, handler: Option<fn()>) {
        controller(tmio).set_card_irq_handler(handler)
    } else {}

    fn ack_card_irq(tmio: Tmio) {
        controller(tmio).ack_card_irq()
    } else {}

    fn transact(
        tmio: Tmio,
        port: Port,
        cmd: u32,
        arg: u32,
        data: Data<'_>,
    ) -> Result<Response, Error> {
        controller(tmio).transact(port, cmd, arg, data)
    } else { Err(Error::INVALID_REQUEST) }
}
