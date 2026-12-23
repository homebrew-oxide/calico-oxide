// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Memory with the firmware of the DS and the user settings.

use crate::spi::{SpiBaudrate, SpiBus, SpiDevice};

pub use calico_abi::nvram::*;

fn begin(bus: &mut SpiBus, command: NvramCmd) {
    bus.start_hold(SpiDevice::NVRAM, SpiBaudrate::Mhz4);
    bus.write(command as u8);
}

/// Waits until the chip has finished writing.
#[doc(alias = "nvramWaitReady")]
pub fn wait_ready(bus: &mut SpiBus) {
    loop {
        let mut status = [0];
        begin(bus, NvramCmd::ReadStatus);
        bus.read_to_end(&mut status, SpiDevice::NVRAM, SpiBaudrate::Mhz4);
        if u32::from(status[0]) & NVRAM_STATUS_WIP == 0 {
            break;
        }
    }
}

/// Manufacturer and type of the chip, with the manufacturer in bits 16 to 23.
#[doc(alias = "nvramReadJedec")]
pub fn read_jedec(bus: &mut SpiBus) -> u32 {
    let mut id = [0; 3];
    begin(bus, NvramCmd::ReadJedec);
    bus.read_to_end(&mut id, SpiDevice::NVRAM, SpiBaudrate::Mhz4);
    u32::from_be_bytes([0, id[0], id[1], id[2]])
}

/// Reads `data` from `addr`, of which 24 bits are used.
#[doc(alias = "nvramReadDataBytes")]
pub fn read(bus: &mut SpiBus, data: &mut [u8], addr: u32) {
    if data.is_empty() {
        return;
    }
    begin(bus, NvramCmd::ReadDataBytes);
    for byte in &addr.to_be_bytes()[1..] {
        bus.write(*byte);
    }
    bus.read_to_end(data, SpiDevice::NVRAM, SpiBaudrate::Mhz4);
}
