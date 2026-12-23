// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! SPI bus, which connects the power chip, the settings memory and the touch screen controller.

use crate::sync::{Mutex, MutexGuard};
use calico_abi::{codec::CdcPage, spi::*};
use calico_hw::regs::*;

pub use calico_abi::spi::{SpiBaudrate, SpiDevice};

pub(crate) struct State {
    pub codec_page: CdcPage,
    pub pen_down: bool,
}

#[doc(alias = "g_spiMutex")]
static SPI: Mutex<State> = Mutex::new(State { codec_page: CdcPage::Dummy, pen_down: false });

/// Exclusive use of the bus. Dropping it releases the bus.
///
/// The drivers of the chips on the bus take a reference to this.
#[doc(alias = "spiUnlock")]
pub struct SpiBus {
    pub(crate) state: MutexGuard<'static, State>,
}

/// Waits until the bus is free and takes it.
#[doc(alias = "spiLock")]
pub fn lock() -> SpiBus {
    SpiBus { state: SPI.lock() }
}

/// Takes the bus if it is free, even in interrupt mode.
pub fn try_lock() -> Option<SpiBus> {
    Some(SpiBus { state: SPI.try_lock()? })
}

impl SpiBus {
    /// Releases the bus while `f` runs.
    pub fn unlocked(self, f: impl FnOnce()) -> Self {
        drop(self);
        f();
        lock()
    }

    #[doc(alias = "spiWaitBusy")]
    pub fn wait_busy(&mut self) {
        while REG_SPICNT.read() & SPICNT_BUSY as u16 != 0 {}
    }

    /// Selects a chip and keeps it selected until after the byte that follows [`Self::end_hold`].
    #[doc(alias = "spiRawStartHold")]
    pub fn start_hold(&mut self, device: SpiDevice, baud: SpiBaudrate) {
        self.wait_busy();
        let cnt = baud as u32 | spicnt_device(device as u32) | SPICNT_HOLD | SPICNT_ENABLE;
        REG_SPICNT.write(cnt as u16);
    }

    #[doc(alias = "spiRawEndHold")]
    pub fn end_hold(&mut self, device: SpiDevice, baud: SpiBaudrate) {
        REG_SPICNT.write((baud as u32 | spicnt_device(device as u32) | SPICNT_ENABLE) as u16);
    }

    /// Starts sending a byte without waiting for the end of the transfer.
    #[doc(alias = "spiRawWriteByteAsync")]
    pub fn write_async(&mut self, data: u8) {
        REG_SPIDATA.write(data.into());
    }

    #[doc(alias = "spiRawWriteByte")]
    pub fn write(&mut self, data: u8) {
        self.write_async(data);
        self.wait_busy();
    }

    /// Sends a byte and returns the byte that arrived meanwhile.
    #[doc(alias = "spiRawWriteReadByte")]
    pub fn transfer(&mut self, data: u8) -> u8 {
        self.write(data);
        REG_SPIDATA.read() as u8
    }

    #[doc(alias = "spiRawReadByte")]
    pub fn read(&mut self) -> u8 {
        self.transfer(0)
    }

    /// Reads into `data` and releases the chip with the last byte.
    pub(crate) fn read_to_end(&mut self, data: &mut [u8], device: SpiDevice, baud: SpiBaudrate) {
        if let Some((last, rest)) = data.split_last_mut() {
            rest.fill_with(|| self.read());
            self.end_hold(device, baud);
            *last = self.read();
        }
    }
}
