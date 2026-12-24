// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Sound and touch screen chip of the DSi.
//!
//! It only answers while it is in DSi mode. In DS mode it behaves like the touch screen controller
//! of the DS, and reads give 0xff here.

use crate::{dsi_only::codec as imp, spi::SpiBus};
use calico_abi::tsc::{TouchPoint, TscResult};
use calico_hw::cell::IrqCell;

pub use calico_abi::codec::*;

static DSI_MODE: IrqCell<bool> = IrqCell::new(false);

pub(crate) fn set_dsi_mode(dsi: bool) {
    DSI_MODE.with(|mode| *mode = dsi);
}

/// Whether the chip runs in DSi mode, which the header of the program requests.
#[doc(alias("cdcIsTwlMode", "g_cdcIsTwlMode"))]
pub fn is_dsi_mode() -> bool {
    DSI_MODE.with(|mode| *mode)
}

/// The chip is in DS mode.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotAvailable;

impl core::fmt::Display for NotAvailable {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("the sound chip is in DS mode")
    }
}

impl core::error::Error for NotAvailable {}

dsi_gates! {
    #[doc(alias = "cdcReadReg")]
    pub fn read(bus: &mut SpiBus, page: CdcPage, reg: u8) -> Result<u8, NotAvailable> {
        imp::read(bus, page, reg)
    } else { Err(NotAvailable) }

    #[doc(alias = "cdcWriteReg")]
    pub fn write(bus: &mut SpiBus, page: CdcPage, reg: u8, value: u8) -> Result<(), NotAvailable> {
        imp::write(bus, page, reg, value)
    } else { Err(NotAvailable) }

    /// Changes the bits in `mask` to those of `value`.
    #[doc(alias = "cdcWriteRegMask")]
    pub fn modify(
        bus: &mut SpiBus,
        page: CdcPage,
        reg: u8,
        mask: u8,
        value: u8,
    ) -> Result<(), NotAvailable> {
        imp::modify(bus, page, reg, mask, value)
    } else { Err(NotAvailable) }

    /// Reads consecutive registers.
    #[doc(alias = "cdcReadRegArray")]
    pub fn read_array(
        bus: &mut SpiBus,
        page: CdcPage,
        reg: u8,
        data: &mut [u8],
    ) -> Result<(), NotAvailable> {
        imp::read_array(bus, page, reg, data)
    } else { Err(NotAvailable) }

    /// Writes consecutive registers.
    #[doc(alias = "cdcWriteRegArray")]
    pub fn write_array(
        bus: &mut SpiBus,
        page: CdcPage,
        reg: u8,
        data: &[u8],
    ) -> Result<(), NotAvailable> {
        imp::write_array(bus, page, reg, data)
    } else { Err(NotAvailable) }

    /// Sets up continuous touch measurements.
    #[doc(alias = "cdcTscInit")]
    pub fn init_touch(bus: &mut SpiBus) -> Result<(), NotAvailable> {
        imp::init_touch(bus)
    } else { Err(NotAvailable) }

    /// Takes the latest touch measurement, and the largest difference between its samples.
    ///
    /// `threshold` is the difference from which on samples count as noise.
    #[doc(alias = "cdcTscReadTouch")]
    pub fn read_touch(bus: &mut SpiBus, threshold: u32) -> (TscResult, TouchPoint, u16) {
        imp::read_touch(bus, threshold)
    } else { (TscResult::None, TouchPoint::default(), 0) }

    /// Switches the microphone amplifier. The bus is released while the converters start.
    #[doc(alias = "cdcMicSetAmp")]
    pub fn set_mic_amp(bus: SpiBus, enable: bool, gain: u8) -> Result<SpiBus, NotAvailable> {
        imp::set_mic_amp(bus, enable, gain)
    } else { Err(NotAvailable) }
}
