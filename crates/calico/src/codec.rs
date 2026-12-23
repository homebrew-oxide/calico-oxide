// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Sound and touch screen chip of the DSi.
//!
//! It only answers while it is in DSi mode. In DS mode it behaves like the touch screen controller
//! of the DS, and reads give 0xff here.

use crate::{
    spi::{SpiBaudrate, SpiBus, SpiDevice},
    thread,
};
use calico_abi::tsc::{TouchPoint, TscResult, decode_codec_samples, max_difference, pick_point};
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

const READ: u8 = 1;

fn begin(bus: &mut SpiBus, command: u8) {
    bus.start_hold(SpiDevice::TSC, SpiBaudrate::Mhz4);
    bus.write(command);
}

fn write_raw(bus: &mut SpiBus, reg: u8, data: u8) {
    begin(bus, reg << 1);
    bus.end_hold(SpiDevice::TSC, SpiBaudrate::Mhz4);
    bus.write_async(data);
}

fn select(bus: &mut SpiBus, page: CdcPage) -> Result<(), NotAvailable> {
    if !is_dsi_mode() {
        return Err(NotAvailable);
    }
    let current = bus.state.codec_page;
    if current != page {
        write_raw(bus, if current == CdcPage::DsMode { 0x7f } else { 0 }, page as u8);
        bus.state.codec_page = page;
    }
    Ok(())
}

#[doc(alias = "cdcReadReg")]
pub fn read(bus: &mut SpiBus, page: CdcPage, reg: u8) -> Result<u8, NotAvailable> {
    let mut data = [0];
    read_array(bus, page, reg, &mut data)?;
    Ok(data[0])
}

#[doc(alias = "cdcWriteReg")]
pub fn write(bus: &mut SpiBus, page: CdcPage, reg: u8, value: u8) -> Result<(), NotAvailable> {
    select(bus, page)?;
    write_raw(bus, reg, value);
    Ok(())
}

/// Changes the bits in `mask` to those of `value`.
#[doc(alias = "cdcWriteRegMask")]
pub fn modify(
    bus: &mut SpiBus,
    page: CdcPage,
    reg: u8,
    mask: u8,
    value: u8,
) -> Result<(), NotAvailable> {
    let old = read(bus, page, reg)?;
    write_raw(bus, reg, old & !mask | value & mask);
    Ok(())
}

/// Reads consecutive registers.
#[doc(alias = "cdcReadRegArray")]
pub fn read_array(
    bus: &mut SpiBus,
    page: CdcPage,
    reg: u8,
    data: &mut [u8],
) -> Result<(), NotAvailable> {
    if !is_dsi_mode() {
        return Err(NotAvailable);
    }
    if data.is_empty() {
        return Ok(());
    }
    select(bus, page)?;
    begin(bus, reg << 1 | READ);
    bus.read_to_end(data, SpiDevice::TSC, SpiBaudrate::Mhz4);
    Ok(())
}

/// Writes consecutive registers.
#[doc(alias = "cdcWriteRegArray")]
pub fn write_array(
    bus: &mut SpiBus,
    page: CdcPage,
    reg: u8,
    data: &[u8],
) -> Result<(), NotAvailable> {
    if !is_dsi_mode() {
        return Err(NotAvailable);
    }
    if let Some((last, rest)) = data.split_last() {
        select(bus, page)?;
        begin(bus, reg << 1);
        for byte in rest {
            bus.write(*byte);
        }
        bus.end_hold(SpiDevice::TSC, SpiBaudrate::Mhz4);
        bus.write_async(*last);
    }
    Ok(())
}

/// Sets up continuous touch measurements.
#[doc(alias = "cdcTscInit")]
pub fn init_touch(bus: &mut SpiBus) -> Result<(), NotAvailable> {
    use CdcTscCtrlReg::*;
    let mut set = |reg: CdcTscCtrlReg, mask, value| match mask {
        0xff => write(bus, CdcPage::TscControl, reg as u8, value),
        _ => modify(bus, CdcPage::TscControl, reg as u8, mask, value),
    };
    // The buffer has to be off during the setup.
    set(BufferMode, 0x80, 0)?;
    // Converter clock divided by 8, for 12-bit samples.
    set(SarAdcCtrl, 0x18, 3 << 3)?;
    // Scan every 2 ms on its own.
    set(ScanModeTimer, 0xff, 0xa0)?;
    set(BufferMode, 0x38, 5 << 3)?;
    // Continuous conversion of X and Y.
    set(BufferMode, 0x40, 0)?;
    set(SarAdcConvMode, 0xff, 0x87)?;
    // Stabilize for 30 us, sense for 300 us, precharge for 30 us, no debouncing.
    set(PanelVoltStblz, 0x07, 4)?;
    set(PrechargeSense, 0x07, 6)?;
    set(PrechargeSense, 0x70, 4 << 4)?;
    set(DebounceTimer, 0x07, 0)?;
    set(BufferMode, 0x80, 1 << 7)
}

/// Takes the latest touch measurement, and the largest difference between its samples.
///
/// `threshold` is the difference from which on samples count as noise.
#[doc(alias = "cdcTscReadTouch")]
pub fn read_touch(bus: &mut SpiBus, threshold: u32) -> (TscResult, TouchPoint, u16) {
    let none = (TscResult::None, TouchPoint::default(), 0);
    let mut control =
        |reg: CdcTscCtrlReg| read(bus, CdcPage::TscControl, reg as u8).unwrap_or(0xff);
    if control(CdcTscCtrlReg::Status0) & 0xc0 == 0x40 {
        return none;
    }
    // The datasheet calls this bit "full", but it is set while there is no data.
    if control(CdcTscCtrlReg::BufferMode) & 0x02 != 0 {
        return none;
    }
    let mut raw = [0; 20];
    if read_array(bus, CdcPage::TscData, 1, &mut raw).is_err() {
        return none;
    }
    let Some((xs, ys)) = decode_codec_samples(&raw) else {
        return none;
    };
    let max_diff = max_difference(&xs).max(max_difference(&ys));
    let (point, result) = pick_point(&xs, &ys, threshold);
    (result, point, max_diff)
}

/// Switches the microphone amplifier. The bus is released while the converters start.
#[doc(alias = "cdcMicSetAmp")]
pub fn set_mic_amp(mut bus: SpiBus, enable: bool, gain: u8) -> Result<SpiBus, NotAvailable> {
    use {CdcTscCtrlReg::*, CdcTscSndReg::*};
    if !enable {
        write(&mut bus, CdcPage::Control, AdcDigitalVolFine as u8, 0x80)?;
        write(&mut bus, CdcPage::Control, AdcDigitalMic as u8, 0)?;
        write(&mut bus, CdcPage::Sound, MicBias as u8, 0)?;
        return Ok(bus);
    }
    write(&mut bus, CdcPage::Sound, MicBias as u8, 0x03)?;
    let adc_on = read(&mut bus, CdcPage::Control, AdcDigitalMic as u8)? & 0x80 != 0;
    let dac_on = read(&mut bus, CdcPage::Control, DacDataPath as u8)? & 0xc0 != 0;
    write(&mut bus, CdcPage::Control, AdcDigitalMic as u8, 0x80)?;
    if !adc_on || !dac_on {
        bus = bus.unlocked(|| thread::sleep_us(20_000));
    }
    write(&mut bus, CdcPage::Control, AdcDigitalVolFine as u8, 0)?;
    write(&mut bus, CdcPage::Sound, MicPga as u8, gain)?;
    Ok(bus)
}
