// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Real-time clock.

use crate::{
    sync::{Mutex, MutexGuard},
    system,
    tick::{self, TickTask},
};
use calico_abi::gpio::*;
use calico_hw::{bios, mem::TRANSFER, regs::REG_RCNT_RTC, shared_field};

pub use calico_abi::rtc::*;

/// The task that counts seconds, while it runs. The lock also protects the pins.
static CLOCK: Mutex<Option<TickTask>> = Mutex::new(None);

fn sleep_us(us: i32) {
    bios::wait_by_loop(us << 3);
}

fn set_pins(pins: u32) {
    REG_RCNT_RTC.write(pins as u16);
}

struct Transfer {
    _lock: MutexGuard<'static, Option<TickTask>>,
}

impl Transfer {
    fn begin(command: u8) -> Self {
        let mut transfer = Self { _lock: CLOCK.lock() };
        set_pins(RCNT_RTC_CS_0 | RCNT_RTC_SCK_1);
        sleep_us(1);
        set_pins(RCNT_RTC_CS_1 | RCNT_RTC_SCK_1);
        sleep_us(1);
        // Commands are sent from the highest bit on, data from the lowest.
        transfer.send(command.reverse_bits());
        transfer
    }

    fn send(&mut self, byte: u8) {
        for i in 0..8 {
            let pins = RCNT_RTC_CS_1 | RCNT_RTC_SIO_OUT | u32::from(byte >> i & 1);
            set_pins(pins | RCNT_RTC_SCK_0);
            sleep_us(5);
            set_pins(pins | RCNT_RTC_SCK_1);
            sleep_us(5);
        }
    }

    fn receive(&mut self) -> u8 {
        (0..8).fold(0, |byte, i| {
            set_pins(RCNT_RTC_CS_1 | RCNT_RTC_SCK_0);
            sleep_us(5);
            set_pins(RCNT_RTC_CS_1 | RCNT_RTC_SCK_1);
            sleep_us(5);
            byte | (REG_RCNT_RTC.read() as u8 & RCNT_RTC_SIO as u8) << i
        })
    }
}

impl Drop for Transfer {
    fn drop(&mut self) {
        set_pins(RCNT_RTC_CS_0 | RCNT_RTC_SCK_1);
    }
}

#[doc(alias = "rtcReadRegister")]
pub fn read(reg: RtcRegister, data: &mut [u8]) {
    let mut transfer = Transfer::begin(rtc_cmd(reg, true));
    data.fill_with(|| transfer.receive());
}

#[doc(alias = "rtcReadRegister8")]
pub fn read8(reg: RtcRegister) -> u8 {
    let mut data = [0];
    read(reg, &mut data);
    data[0]
}

#[doc(alias = "rtcWriteRegister")]
pub fn write(reg: RtcRegister, data: &[u8]) {
    let mut transfer = Transfer::begin(rtc_cmd(reg, false));
    for byte in data {
        transfer.send(*byte);
    }
}

#[doc(alias = "rtcWriteRegister8")]
pub fn write8(reg: RtcRegister, value: u8) {
    write(reg, &[value]);
}

/// Resets the clock if it lost power, and selects 24-hour mode without interrupts.
#[doc(alias = "rtcInit")]
#[cold]
#[inline(never)]
pub fn init() {
    let mut status1 = read8(RtcRegister::Status1);
    let status2 = read8(RtcRegister::Status2);
    let lost_power = u32::from(status1) & (RTC_STATUS1_BLD | RTC_STATUS1_POC) != 0;
    if lost_power || u32::from(status2) & RTC_STATUS2_TEST != 0 {
        write8(RtcRegister::Status1, status1 | RTC_STATUS1_RESET as u8);
        status1 = read8(RtcRegister::Status1);
        if system::is_dsi_mode() {
            // The Atheros wireless module takes its 32768 Hz clock from the FOUT pin of the RTC.
            write8(RtcRegister::FoutHi, 0x80);
            write8(RtcRegister::FoutLo, 0);
        }
    }
    if u32::from(status1) & RTC_STATUS1_24HRS == 0 {
        write8(RtcRegister::Status1, status1 | RTC_STATUS1_24HRS as u8);
    }
    write8(RtcRegister::Status2, 0);
}

#[doc(alias = "rtcReadDateTime")]
pub fn read_date_time() -> DateTime {
    let mut raw = [0; 7];
    read(RtcRegister::DateTime, &mut raw);
    DateTime::from_register(raw)
}

#[doc(alias = "rtcReadUnixTime")]
pub fn read_unix_time() -> u32 {
    read_date_time().to_unix()
}

fn count_second() {
    let time = shared_field!(TRANSFER, unix_time);
    time.write(time.read().wrapping_add(1));
}

/// Publishes the time for both processors and keeps it running, see
/// [`unix_time`](system::unix_time).
#[doc(alias = "rtcSyncTime")]
#[cold]
#[inline(never)]
pub fn sync_time() -> Result<(), tick::TooManyTasks> {
    *CLOCK.lock() = None;
    shared_field!(TRANSFER, unix_time).write(read_unix_time());
    let second = tick::ticks_from_hz(1);
    // Starting in the middle of a second halves the average error.
    let task = TickTask::start(&count_second, second / 2, second)?;
    *CLOCK.lock() = Some(task);
    Ok(())
}

/// Reads the clock again if it is in use, because ticks do not count during sleep.
pub(crate) fn resync_time() {
    if CLOCK.lock().is_some() {
        // The slot of the old task is free again.
        let _ = sync_time();
    }
}
