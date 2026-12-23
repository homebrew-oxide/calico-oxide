// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! SD host controller of the DSi: registers, and what a card needs from the driver.
//!
//! Two hardware bugs matter to drivers. Writes to 32-bit registers corrupt data unless they are
//! split into two 16-bit writes. The 32-bit FIFO hangs with small blocks, so blocks under
//! [`MIN_FIFO32_BLOCK`] bytes have to use the 16-bit one.

use calico_abi::sysclock::SYSTEM_CLOCK;

pub const TMIO_CMD: u32 = 0x000;
pub const TMIO_PORTSEL: u32 = 0x002;
/// 32-bit (2x 16-bit)
pub const TMIO_CMDARG: u32 = 0x004;
pub const TMIO_STOP: u32 = 0x008;
pub const TMIO_BLKCNT: u32 = 0x00a;
/// 128-bit (8x 16-bit)
pub const TMIO_CMDRESP: u32 = 0x00c;
/// 32-bit (2x 16-bit)
pub const TMIO_STAT: u32 = 0x01c;
/// 32-bit (2x 16-bit)
pub const TMIO_MASK: u32 = 0x020;
pub const TMIO_CLKCTL: u32 = 0x024;
pub const TMIO_BLKLEN: u32 = 0x026;
pub const TMIO_OPTION: u32 = 0x028;
/// 32-bit (2x 16-bit)
pub const TMIO_ERROR: u32 = 0x02c;
pub const TMIO_FIFO16: u32 = 0x030;
pub const TMIO_SDIOCTL: u32 = 0x034;
pub const TMIO_SDIO_STAT: u32 = 0x036;
pub const TMIO_SDIO_MASK: u32 = 0x038;
pub const TMIO_FIFOCTL: u32 = 0x0d8;
pub const TMIO_RESET: u32 = 0x0e0;
pub const TMIO_VERSION: u32 = 0x0e2;
/// ????
pub const TMIO_POWER: u32 = 0x0f2;
pub const TMIO_EXT_SDIO: u32 = 0x0f4;
pub const TMIO_EXT_WRPROT: u32 = 0x0f6;
/// 32-bit (2x 16-bit)
pub const TMIO_EXT_STAT: u32 = 0x0f8;
/// 32-bit (2x 16-bit)
pub const TMIO_EXT_MASK: u32 = 0x0fc;
pub const TMIO_CNT32: u32 = 0x100;
pub const TMIO_BLKLEN32: u32 = 0x104;
pub const TMIO_BLKCNT32: u32 = 0x108;

#[doc(alias = "TMIO_CMD_INDEX")]
pub const fn tmio_cmd_index(x: u32) -> u32 {
    x & 0x3f
}

pub const TMIO_CMD_TYPE_CMD: u32 = 0 << 6;
pub const TMIO_CMD_TYPE_ACMD: u32 = 1 << 6;
pub const TMIO_CMD_RESP_AUTO: u32 = 0 << 8;
pub const TMIO_CMD_RESP_NONE: u32 = 3 << 8;
pub const TMIO_CMD_RESP_48: u32 = 4 << 8;
pub const TMIO_CMD_RESP_48_BUSY: u32 = 5 << 8;
pub const TMIO_CMD_RESP_136: u32 = 6 << 8;
pub const TMIO_CMD_RESP_48_NOCRC: u32 = 7 << 8;
pub const TMIO_CMD_RESP_MASK: u32 = 7 << 8;
pub const TMIO_CMD_NO_TX: u32 = 0 << 11;
pub const TMIO_CMD_TX: u32 = 1 << 11;
pub const TMIO_CMD_TX_WRITE: u32 = 0 << 12;
pub const TMIO_CMD_TX_READ: u32 = 1 << 12;
pub const TMIO_CMD_TX_SINGLE: u32 = 0 << 13;
pub const TMIO_CMD_TX_MULTI: u32 = 1 << 13;
pub const TMIO_CMD_TX_SDIO: u32 = 1 << 14;

#[doc(alias = "TMIO_PORTSEL_NUMPORTS")]
pub const fn tmio_portsel_numports(x: u32) -> u32 {
    (x >> 8) & 7
}

#[doc(alias = "TMIO_PORTSEL_PORT")]
pub const fn tmio_portsel_port(x: u32) -> u32 {
    x & 3
}

pub const TMIO_STOP_DO_STOP: u32 = 1 << 0;
pub const TMIO_STOP_AUTO_STOP: u32 = 1 << 8;
pub const TMIO_STAT_CMD_RESPEND: u32 = 1 << 0;
pub const TMIO_STAT_CMD_DATAEND: u32 = 1 << 2;
pub const TMIO_STAT_PORT0_REMOVE: u32 = 1 << 3;
pub const TMIO_STAT_PORT0_INSERT: u32 = 1 << 4;
pub const TMIO_STAT_PORT0_D3_REMOVE: u32 = 1 << 8;
pub const TMIO_STAT_PORT0_D3_INSERT: u32 = 1 << 9;
pub const TMIO_STAT_BAD_CMD_INDEX: u32 = 1 << 16;
pub const TMIO_STAT_BAD_CRC: u32 = 1 << 17;
pub const TMIO_STAT_BAD_STOP_BIT: u32 = 1 << 18;
pub const TMIO_STAT_DATA_TIMEOUT: u32 = 1 << 19;
pub const TMIO_STAT_RX_OVERFLOW: u32 = 1 << 20;
pub const TMIO_STAT_TX_UNDERRUN: u32 = 1 << 21;
pub const TMIO_STAT_CMD_TIMEOUT: u32 = 1 << 22;
pub const TMIO_STAT_FIFO16_RECV: u32 = 1 << 24;
pub const TMIO_STAT_FIFO16_SEND: u32 = 1 << 25;
pub const TMIO_STAT_UNK27: u32 = 1 << 27;
pub const TMIO_STAT_ILL_ACCESS: u32 = 1 << 31;
pub const TMIO_STAT_PORT0_DETECT: u32 = 1 << 5;
pub const TMIO_STAT_PORT0_NOWRPROT: u32 = 1 << 7;
pub const TMIO_STAT_PORT0_D3_DETECT: u32 = 1 << 10;
pub const TMIO_STAT_SD_DATA0_PIN: u32 = 1 << 23;
pub const TMIO_STAT_UNK29: u32 = 1 << 29;
pub const TMIO_STAT_CMD_BUSY: u32 = 1 << 30;

#[doc(alias = "TMIO_CLKCTL_DIV")]
pub const fn tmio_clkctl_div(x: u32) -> u32 {
    x & 0xff
}

pub const TMIO_CLKCTL_ENABLE: u32 = 1 << 8;
pub const TMIO_CLKCTL_AUTO: u32 = 1 << 9;
pub const TMIO_CLKCTL_UNK10: u32 = 1 << 10;

#[doc(alias = "TMIO_OPTION_DETECT")]
pub const fn tmio_option_detect(x: u32) -> u32 {
    x & 0xf
}

#[doc(alias = "TMIO_OPTION_TIMEOUT")]
pub const fn tmio_option_timeout(x: u32) -> u32 {
    (x & 0xf) << 4
}

pub const TMIO_OPTION_NO_C2: u32 = 1 << 14;
pub const TMIO_OPTION_BUS_WIDTH1: u32 = 1 << 15;
pub const TMIO_OPTION_BUS_WIDTH4: u32 = 0 << 15;
pub const TMIO_FIFOCTL_MODE16: u32 = 0 << 1;
pub const TMIO_FIFOCTL_MODE32: u32 = 1 << 1;
pub const TMIO_FIFOCTL_UNK5: u32 = 1 << 5;
pub const TMIO_EXT_SDIO_IRQ_ENABLE: u32 = 1 << 0;
pub const TMIO_CNT32_ENABLE: u32 = 1 << 1;
pub const TMIO_CNT32_STAT_RECV: u32 = 1 << 8;
/// Yes, this is the opposite
pub const TMIO_CNT32_STAT_NOT_SEND: u32 = 1 << 9;
pub const TMIO_CNT32_FIFO_CLEAR: u32 = 1 << 10;
pub const TMIO_CNT32_IE_RECV: u32 = 1 << 11;
pub const TMIO_CNT32_IE_SEND: u32 = 1 << 12;

/// Status bits that end a command with an error.
pub const ERROR_BITS: u32 = TMIO_STAT_BAD_CMD_INDEX
    | TMIO_STAT_BAD_CRC
    | TMIO_STAT_BAD_STOP_BIT
    | TMIO_STAT_DATA_TIMEOUT
    | TMIO_STAT_RX_OVERFLOW
    | TMIO_STAT_TX_UNDERRUN
    | TMIO_STAT_CMD_TIMEOUT
    | TMIO_STAT_ILL_ACCESS;

/// Smallest block that is known to work with the 32-bit FIFO.
pub const MIN_FIFO32_BLOCK: usize = 0x80;

/// Why a command failed, as `TMIO_STAT_*` bits. 0 stands for an error that the card reported.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Error(pub u32);

impl Error {
    /// The card itself refused the command.
    pub const CARD: Self = Self(0);
    /// The request does not fit the card or the controller.
    pub const INVALID_REQUEST: Self = Self(TMIO_STAT_ILL_ACCESS);
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match *self {
            Self::CARD => f.write_str("card reported an error"),
            Self(status) => write!(f, "SD host controller error {status:#010x}"),
        }
    }
}

impl core::error::Error for Error {}

/// How to talk to a card.
#[doc(alias = "TmioPort")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Port {
    /// Value for `TMIO_CLKCTL`, see [`select_clock`].
    pub clock: u16,
    pub num: u8,
    /// Data lines, 1 or 4.
    pub width: u8,
}

/// Response of a card, with the lowest bits first.
#[doc(alias = "TmioResp")]
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
#[repr(transparent)]
pub struct Response(pub [u32; 4]);

impl Response {
    /// Interprets the response registers after the command `cmd`.
    pub const fn from_regs(cmd: u32, regs: [u32; 4]) -> Self {
        match cmd & TMIO_CMD_RESP_MASK {
            TMIO_CMD_RESP_48 | TMIO_CMD_RESP_48_BUSY | TMIO_CMD_RESP_48_NOCRC => {
                Self([regs[0], 0, 0, 0])
            }
            // The two commands that return a CID keep it unshifted.
            TMIO_CMD_RESP_136 if matches!(tmio_cmd_index(cmd), 2 | 10) => Self(regs),
            TMIO_CMD_RESP_136 => Self(shift_up(regs)),
            _ => Self([0; 4]),
        }
    }

    /// The first 32 bits, which is all that short responses have.
    pub const fn word(self) -> u32 {
        self.0[0]
    }
}

pub(crate) const fn shift_up(r: [u32; 4]) -> [u32; 4] {
    [r[0] << 8, r[1] << 8 | r[0] >> 24, r[2] << 8 | r[1] >> 24, r[3] << 8 | r[2] >> 24]
}

/// Data that goes with a command, in blocks of `block_size` bytes.
#[doc(alias = "TmioTx")]
#[derive(Debug)]
pub enum Data<'a> {
    None,
    Read { buffer: &'a mut [u8], block_size: usize },
    Write { buffer: &'a [u8], block_size: usize },
}

impl Data<'_> {
    /// Block size and number of blocks for the controller. `None` if the buffer is not made of
    /// whole blocks or too long.
    pub fn blocks(&self) -> Option<(u16, u16)> {
        let (len, block_size) = match self {
            Self::None => return Some((0, 0)),
            Self::Read { buffer, block_size } => (buffer.len(), *block_size),
            Self::Write { buffer, block_size } => (buffer.len(), *block_size),
        };
        let count = len.checked_div(block_size).filter(|n| n * block_size == len && *n != 0)?;
        Some((block_size.try_into().ok()?, count.try_into().ok()?))
    }
}

/// Controller that a card is connected to.
pub trait Host {
    /// Runs one command and waits until it ends, including its data.
    fn transact(&self, port: Port, cmd: u32, arg: u32, data: Data<'_>) -> Result<Response, Error>;

    fn sleep_us(&self, us: u32);
}

impl<H: Host + ?Sized> Host for &H {
    fn transact(&self, port: Port, cmd: u32, arg: u32, data: Data<'_>) -> Result<Response, Error> {
        (**self).transact(port, cmd, arg, data)
    }

    fn sleep_us(&self, us: u32) {
        (**self).sleep_us(us)
    }
}

/// Fastest divider that does not exceed `freq` Hz, or the slowest one (65 kHz).
#[doc(alias = "tmioSelectClock")]
pub const fn select_clock(freq: u32) -> u16 {
    let mut shift = 8;
    while shift > 0 {
        if freq < SYSTEM_CLOCK >> shift {
            return 0x80 >> (8 - shift);
        }
        shift -= 1;
    }
    0
}

/// Decodes the maximum speed field of cards into bits per second. 0 for reserved values.
#[doc(alias = "tmioDecodeTranSpeed")]
pub const fn decode_tran_speed(speed: u8) -> u32 {
    // Tens of kbit/s.
    const UNITS: [u32; 4] = [10, 100, 1000, 10000];
    // Tenths.
    const MULTIPLIERS: [u32; 16] = [0, 10, 12, 13, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60, 70, 80];
    let unit = speed as usize & 7;
    if unit < UNITS.len() { 1000 * UNITS[unit] * MULTIPLIERS[speed as usize >> 3 & 0xf] } else { 0 }
}

#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use std::{cell::RefCell, vec::Vec};

    /// Host with a card that `reply` simulates. It keeps a log of commands and arguments.
    pub struct FakeHost<F> {
        pub reply: F,
        pub log: RefCell<Vec<(u32, u32)>>,
    }

    impl<F: Fn(u32, u32, Data<'_>) -> Result<[u32; 4], Error>> FakeHost<F> {
        pub fn new(reply: F) -> Self {
            Self { reply, log: RefCell::default() }
        }
    }

    impl<F: Fn(u32, u32, Data<'_>) -> Result<[u32; 4], Error>> Host for FakeHost<F> {
        fn transact(&self, _: Port, cmd: u32, arg: u32, data: Data<'_>) -> Result<Response, Error> {
            self.log.borrow_mut().push((tmio_cmd_index(cmd), arg));
            (self.reply)(tmio_cmd_index(cmd), arg, data).map(Response)
        }

        fn sleep_us(&self, _: u32) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clocks() {
        // From the C function.
        let cases = [
            (100_000, 0x80),
            (131_000, 0x40),
            (400_000, 0x20),
            (3_000_000, 0x04),
            (16_000_000, 0x01),
            (25_000_000, 0x00),
            (50_000_000, 0x00),
        ];
        for (freq, expected) in cases {
            assert_eq!(select_clock(freq), expected, "{freq}");
        }
        assert_eq!(decode_tran_speed(0x32), 25_000_000);
        assert_eq!(decode_tran_speed(0x2a), 20_000_000);
        assert_eq!(decode_tran_speed(0x34), 0);
    }

    #[test]
    fn responses() {
        let regs = [0x4433_2211, 0x8877_6655, 0xccbb_aa99, 0x00ff_eedd];
        assert_eq!(Response::from_regs(TMIO_CMD_RESP_48 | 13, regs).0, [regs[0], 0, 0, 0]);
        assert_eq!(Response::from_regs(TMIO_CMD_RESP_136 | 2, regs).0, regs);
        assert_eq!(
            Response::from_regs(TMIO_CMD_RESP_136 | 9, regs).0,
            [0x3322_1100, 0x7766_5544, 0xbbaa_9988, 0xffee_ddcc]
        );
        assert_eq!(Response::from_regs(TMIO_CMD_RESP_NONE, regs).0, [0; 4]);
    }

    #[test]
    fn block_counts() {
        let mut buffer = [0; 1024];
        assert_eq!(Data::Read { buffer: &mut buffer, block_size: 512 }.blocks(), Some((512, 2)));
        assert_eq!(Data::Write { buffer: &buffer[..100], block_size: 512 }.blocks(), None);
        assert_eq!(Data::Write { buffer: &[], block_size: 512 }.blocks(), None);
        assert_eq!(Data::Write { buffer: &buffer, block_size: 0 }.blocks(), None);
        assert_eq!(Data::None.blocks(), Some((0, 0)));
    }
}
