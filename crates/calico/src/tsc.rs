// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Touch screen controller of the DS.

use crate::spi::{SpiBaudrate, SpiBus, SpiDevice};
use calico_abi::gpio::RCNT_EXT_PENIRQ;
use calico_hw::regs::REG_RCNT_EXT;

pub use calico_abi::tsc::*;

fn begin(bus: &mut SpiBus, channel: TscChannel, conv: TscConvMode, power: TscPowerMode) -> u8 {
    let command = tsc_make_cmd(channel, conv, power);
    bus.start_hold(SpiDevice::TSC, SpiBaudrate::Mhz2);
    bus.write(command);
    command
}

/// Reads two bytes and releases the chip.
fn finish(bus: &mut SpiBus) -> [u8; 2] {
    let mut data = [0; 2];
    bus.read_to_end(&mut data, SpiDevice::TSC, SpiBaudrate::Mhz2);
    data
}

/// Puts the controller into the mode where it reports touches through a pin.
#[doc(alias = "tscInit")]
pub fn init(bus: &mut SpiBus) {
    begin(bus, TscChannel::T0, TscConvMode::Bits12, TscPowerMode::Auto);
    finish(bus);
}

fn pen_down(bus: &mut SpiBus) -> bool {
    init(bus);
    REG_RCNT_EXT.read() & RCNT_EXT_PENIRQ as u16 == 0
}

fn detect(bus: &mut SpiBus) -> TscResult {
    if pen_down(bus) {
        TscResult::Valid
    } else if bus.state.pen_down && pen_down(bus) {
        // The signal went away for a moment only.
        TscResult::Noisy
    } else {
        TscResult::None
    }
}

fn read_samples(bus: &mut SpiBus, channel: TscChannel) -> [u16; 5] {
    let command = begin(bus, channel, TscConvMode::Bits12, TscPowerMode::AdcOn);
    let mut samples = [0; 5];
    for sample in samples.iter_mut().rev() {
        let high = u16::from(bus.read() & 0x7f);
        let low = u16::from(bus.transfer(command));
        *sample = low >> 3 | high << 5;
    }
    // This ends a sixth conversion, whose result is not used.
    bus.end_hold(SpiDevice::TSC, SpiBaudrate::Mhz2);
    bus.write(0);
    samples
}

/// Measures the touch position, and the largest difference between its samples.
///
/// `threshold` is the difference from which on samples count as noise.
#[doc(alias = "tscReadTouch")]
pub fn read_touch(bus: &mut SpiBus, threshold: u32) -> (TscResult, TouchPoint, u16) {
    let first = detect(bus);
    if first == TscResult::None {
        bus.state.pen_down = false;
        return (TscResult::None, TouchPoint::default(), 0);
    }
    let xs = read_samples(bus, TscChannel::X);
    let ys = read_samples(bus, TscChannel::Y);
    // The samples only count if the pen is still down after them.
    bus.state.pen_down = detect(bus) == TscResult::Valid;
    if !bus.state.pen_down {
        return (TscResult::None, TouchPoint::default(), 0);
    }
    let (x, x_result) = pick_sample(&xs, threshold);
    let (y, y_result) = pick_sample(&ys, threshold);
    let noisy = [first, x_result, y_result].contains(&TscResult::Noisy);
    let result = if noisy { TscResult::Noisy } else { TscResult::Valid };
    (result, TouchPoint { x, y }, max_difference(&xs).max(max_difference(&ys)))
}

#[doc(alias = "tscReadChannel8")]
pub fn read_channel8(bus: &mut SpiBus, channel: TscChannel) -> u8 {
    begin(bus, channel, TscConvMode::Bits8, TscPowerMode::Auto);
    let [high, low] = finish(bus);
    high << 1 | low >> 7
}

#[doc(alias = "tscReadChannel12")]
pub fn read_channel12(bus: &mut SpiBus, channel: TscChannel) -> u16 {
    begin(bus, channel, TscConvMode::Bits12, TscPowerMode::Auto);
    let [high, low] = finish(bus);
    u16::from(high & 0x7f) << 5 | u16::from(low) >> 3
}
