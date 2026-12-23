// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Atheros AR6002, AR6013 and AR6014, the wireless hardware of the DSi.
//!
//! The chip runs a firmware that the system loads before it starts a program. The driver only
//! restarts it. [`Device`] sends commands and packets from any thread, and [`Receiver`] handles
//! what comes back in a thread of its own.

use crate::{
    netbuf::PacketAllocator,
    sdio::{Card, SDIO_BLOCK_SZ},
    tmio::{self, Host},
    wire::{Wire, wire},
};

mod bmi;
mod htc;
mod wmi;

pub use bmi::*;
pub use htc::*;
pub use wmi::*;

/// What the driver needs from the system.
pub trait System: PacketAllocator {
    type Host: Host;

    /// Controller that the chip is connected to.
    fn host(&self) -> &Self::Host;

    /// Waits until the chip has room for `needed` more messages, and takes it. Returns how much is
    /// left.
    fn take_credits(&self, needed: u32) -> u32;

    /// The chip has room for `credits` more messages.
    fn add_credits(&self, credits: u32);

    /// The chip started over, and has room for `credits` messages.
    fn set_credits(&self, credits: u32);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    Host(tmio::Error),
    /// The card is a different one.
    UnknownCard,
    ResetFailed,
    /// The chip did not answer in time.
    Timeout,
    /// The chip sent something that makes no sense.
    Protocol,
    /// A service of the chip is not available.
    Service(Ar6kHtcSrvStatus),
    /// The packet is too large or has not enough headroom.
    InvalidPacket,
}

impl From<tmio::Error> for Error {
    fn from(error: tmio::Error) -> Self {
        Self::Host(error)
    }
}

/// Registers of SDIO function 1.
mod regs {
    pub const HOST_INT_STATUS: u32 = 0x400;
    pub const INT_STATUS_ENABLE: u32 = 0x418;
    pub const COUNT_DEC: u32 = 0x450;
    pub const WINDOW_DATA: u32 = 0x474;
    pub const WINDOW_WRITE_ADDR: u32 = 0x478;
    pub const WINDOW_READ_ADDR: u32 = 0x47c;
    /// End of the mailbox. Writing the last byte finishes a message.
    pub const MBOX_END: u32 = 0x1000;
}

/// Offsets in the host interest area of the chip.
mod hia {
    pub const APP_HOST_INTEREST: u32 = 0x00;
    pub const BOARD_DATA_INITIALIZED: u32 = 0x58;
    pub const MBOX_IO_BLOCK_SZ: u32 = 0x6c;
    pub const MBOX_ISR_YIELD_LIMIT: u32 = 0x74;
}

const INT_MBOX_DATA: u8 = 1 << 0;
const INT_COUNTER: u8 = 1 << 4;
const INT_CPU: u8 = 1 << 6;
const INT_ERROR: u8 = 1 << 7;
const ENABLED_INTS: u8 = INT_MBOX_DATA | INT_COUNTER | INT_CPU | INT_ERROR;

wire! {
    pub struct Ar6kIrqEnableRegs = 4 {
        pub int_status_enable: u8,
        pub cpu_int_status_enable: u8,
        pub error_status_enable: u8,
        pub counter_int_status_enable: u8,
    }

    pub struct Ar6kIrqProcRegs = 16 {
        pub host_int_status: u8,
        pub cpu_int_status: u8,
        pub error_int_status: u8,
        pub counter_int_status: u8,
        pub mbox_frame: u8,
        pub rx_lookahead_valid: u8,
        pub _pad: [u8; 2],
        /// First word of the next message in each mailbox.
        pub rx_lookahead: u32,
        pub rx_lookahead1: u32,
    }
}

impl Ar6kIrqProcRegs {
    /// First word of the message that waits in mailbox 0.
    fn lookahead(&self) -> Option<u32> {
        (self.rx_lookahead_valid & 1 != 0).then_some(self.rx_lookahead)
    }
}

/// Service that a message can be for.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
struct Ar6kEndpoint {
    /// 0 if there is no service.
    service_id: u16,
    max_msg_size: u16,
}

/// Chip that runs its firmware.
#[doc(alias = "Ar6kDev")]
#[derive(Clone, Copy, Debug)]
pub struct Device<S> {
    system: S,
    card: Card,
    chip_id: u32,
    /// Address of the host interest area.
    hia_addr: u32,
    target: Ar6kBmiTargetInfo,
    credit_size: u16,
    /// Credits for the largest message.
    max_msg_credits: u32,
    /// The endpoint IDs start at 1.
    endpoints: [Ar6kEndpoint; Ar6kHtcEndpointId::Last as usize],
    ctrl_endpoint: u8,
    /// For voice, video, best effort and background traffic.
    data_endpoints: [u8; 4],
}

impl<S: System> Device<S> {
    /// Restarts the firmware and connects to its services.
    #[doc(alias = "ar6kDevInit")]
    pub fn init(system: S, card: Card) -> Result<Self, Error> {
        const ATHEROS: u16 = 0x0271;
        const BOARD_INIT_TIMEOUT_MS: u32 = 2000;

        let manfid = card.manfid();
        let hia_addr = match (manfid.code, manfid.id) {
            (ATHEROS, 0x0200) => 0x500400,
            (ATHEROS, 0x0201) => 0x520000,
            _ => return Err(Error::UnknownCard),
        };
        let mut dev = Self {
            system,
            card,
            chip_id: 0,
            hia_addr,
            target: Ar6kBmiTargetInfo::default(),
            credit_size: 0,
            max_msg_credits: 0,
            endpoints: Default::default(),
            ctrl_endpoint: 0,
            data_endpoints: [0; 4],
        };
        // An earlier program may have left them on.
        dev.set_irq_enable(false)?;
        dev.chip_id = dev.read_reg_diag(0x40ec)?;
        // Without a firmware, the chip already waits for commands of the boot loader.
        if dev.is_board_initialized()? {
            dev.reset()?;
        }

        dev.target = dev.bmi_get_target_info()?;
        let hia = |offset| hia_addr + offset;
        dev.bmi_write_memory_word(hia(hia::APP_HOST_INTEREST), AR6K_HTC_PROTOCOL_VER)?;
        // The clock control and CPU clock registers.
        dev.bmi_write_soc_reg(0x4028, 5)?;
        dev.bmi_write_soc_reg(0x4020, 0)?;
        dev.bmi_write_memory_word(hia(hia::MBOX_IO_BLOCK_SZ), SDIO_BLOCK_SZ)?;
        dev.bmi_write_memory_word(hia(hia::MBOX_ISR_YIELD_LIMIT), 0x63)?;
        dev.bmi_done()?;

        let mut attempts = 0;
        while !dev.is_board_initialized()? {
            attempts += 1;
            if attempts == BOARD_INIT_TIMEOUT_MS {
                return Err(Error::Timeout);
            }
            dev.host().sleep_us(1000);
        }

        dev.htc_init()?;
        dev.ctrl_endpoint = dev.htc_connect_service(Ar6kHtcSrvId::WmiControl, 0)?;
        let flags = AR6K_HTC_CONN_FLAG_REDUCE_CREDIT_DRIBBLE | AR6K_HTC_CONN_FLAG_THRESHOLD_0_5;
        for (i, service) in [
            (2, Ar6kHtcSrvId::WmiDataBe),
            (3, Ar6kHtcSrvId::WmiDataBk),
            (1, Ar6kHtcSrvId::WmiDataVi),
            (0, Ar6kHtcSrvId::WmiDataVo),
        ] {
            dev.data_endpoints[i] = dev.htc_connect_service(service, flags)?;
        }
        dev.htc_setup_complete()?;

        dev.set_irq_enable(true)?;
        dev.card.set_irq_enable(dev.host(), 1, true)?;
        Ok(dev)
    }

    /// Stops the interrupts of the chip.
    pub fn shut_down(&self) -> Result<(), Error> {
        self.set_irq_enable(false)?;
        Ok(self.card.set_irq_enable(self.host(), 1, false)?)
    }

    pub fn chip_id(&self) -> u32 {
        self.chip_id
    }

    pub fn target_info(&self) -> Ar6kBmiTargetInfo {
        self.target
    }

    pub fn system(&self) -> &S {
        &self.system
    }

    fn host(&self) -> &S::Host {
        self.system.host()
    }

    /// Lets the chip boot into its boot loader.
    fn reset(&self) -> Result<(), Error> {
        self.write_reg_diag(0x4000, 0x100)?;
        self.host().sleep_us(50_000);
        let reset_cause = self.read_reg_diag(0x40c0)?;
        if reset_cause & 7 == 2 { Ok(()) } else { Err(Error::ResetFailed) }
    }

    fn is_board_initialized(&self) -> Result<bool, Error> {
        Ok(self.read_reg_diag(self.hia_addr + hia::BOARD_DATA_INITIALIZED)? != 0)
    }

    fn read<T: Wire>(&self, addr: u32) -> Result<T, Error> {
        let mut buffer = [0; 16];
        let bytes = &mut buffer[..T::SIZE];
        self.card.read_extended(self.host(), 1, addr, bytes)?;
        Ok(T::decode(bytes))
    }

    fn write<T: Wire>(&self, addr: u32, value: T) -> Result<(), Error> {
        let mut buffer = [0; 16];
        let bytes = &mut buffer[..T::SIZE];
        value.encode(bytes);
        Ok(self.card.write_extended(self.host(), 1, addr, bytes)?)
    }

    fn set_window(&self, reg: u32, addr: u32) -> Result<(), Error> {
        let [low, high @ ..] = addr.to_le_bytes();
        self.write(reg + 1, high)?;
        // The lowest byte starts the access.
        self.write(reg, low)
    }

    /// Reads a word of the memory of the chip.
    #[doc(alias = "ar6kDevReadRegDiag")]
    pub fn read_reg_diag(&self, addr: u32) -> Result<u32, Error> {
        self.set_window(regs::WINDOW_READ_ADDR, addr)?;
        self.read(regs::WINDOW_DATA)
    }

    #[doc(alias = "ar6kDevWriteRegDiag")]
    pub fn write_reg_diag(&self, addr: u32, value: u32) -> Result<(), Error> {
        self.write(regs::WINDOW_DATA, value)?;
        self.set_window(regs::WINDOW_WRITE_ADDR, addr)
    }

    fn set_irq_enable(&self, enable: bool) -> Result<(), Error> {
        let regs = if enable {
            Ar6kIrqEnableRegs {
                int_status_enable: ENABLED_INTS,
                cpu_int_status_enable: 0,
                // RX underflow and TX overflow.
                error_status_enable: 1 << 1 | 1 << 0,
                // Failed assertions.
                counter_int_status_enable: 1 << 0,
            }
        } else {
            Ar6kIrqEnableRegs::default()
        };
        self.write(regs::INT_STATUS_ENABLE, regs)
    }

    fn irq_regs(&self) -> Result<Ar6kIrqProcRegs, Error> {
        self.read(regs::HOST_INT_STATUS)
    }

    /// Waits for a message and returns its first word.
    fn poll_lookahead(&self) -> Result<u32, Error> {
        for _ in 0..200 {
            let regs = self.irq_regs()?;
            if regs.host_int_status & INT_MBOX_DATA != 0
                && let Some(lookahead) = regs.lookahead()
            {
                return Ok(lookahead);
            }
            self.host().sleep_us(10_000);
        }
        Err(Error::Timeout)
    }

    /// Writes a message of whole blocks to the mailbox.
    fn send_blocks(&self, blocks: &[u8]) -> Result<(), Error> {
        let addr = regs::MBOX_END - blocks.len() as u32;
        Ok(self.card.write_extended(self.host(), 1, addr, blocks)?)
    }

    fn receive_blocks(&self, blocks: &mut [u8]) -> Result<(), Error> {
        let addr = regs::MBOX_END - blocks.len() as u32;
        Ok(self.card.read_extended(self.host(), 1, addr, blocks)?)
    }
}

/// Size of the blocks that carry a message of `len` bytes.
const fn padded_len(len: usize) -> usize {
    len.next_multiple_of(SDIO_BLOCK_SZ as usize)
}

#[cfg(test)]
mod tests;
