// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! SDIO cards, which the wireless hardware of the DSi is.

use crate::tmio::*;

pub const SDIO_CMD_GO_IDLE: u32 = tmio_cmd_index(0) | TMIO_CMD_RESP_NONE;
pub const SDIO_CMD_GET_RELATIVE_ADDR: u32 = tmio_cmd_index(3) | TMIO_CMD_RESP_48;
pub const SDIO_CMD_SEND_OP_COND: u32 = tmio_cmd_index(5) | TMIO_CMD_RESP_48_NOCRC;
pub const SDIO_CMD_SELECT_CARD: u32 = tmio_cmd_index(7) | TMIO_CMD_RESP_48_BUSY;
pub const SDIO_CMD_RW_DIRECT: u32 = tmio_cmd_index(52) | TMIO_CMD_RESP_48;
pub const SDIO_CMD_RW_EXTENDED: u32 =
    tmio_cmd_index(53) | TMIO_CMD_RESP_48 | TMIO_CMD_TX | TMIO_CMD_TX_SDIO;

#[doc(alias = "SDIO_RW_DIRECT_DATA")]
pub const fn sdio_rw_direct_data(x: u32) -> u32 {
    x & 0xff
}

#[doc(alias = "SDIO_RW_DIRECT_ADDR")]
pub const fn sdio_rw_direct_addr(x: u32) -> u32 {
    (x & 0x1ffff) << 9
}

pub const SDIO_RW_DIRECT_WR_RD: u32 = 1 << 27;

#[doc(alias = "SDIO_RW_DIRECT_FUNC")]
pub const fn sdio_rw_direct_func(x: u32) -> u32 {
    (x & 7) << 28
}

pub const SDIO_RW_DIRECT_READ: u32 = 0 << 31;
pub const SDIO_RW_DIRECT_WRITE: u32 = 1 << 31;

#[doc(alias = "SDIO_RW_EXTENDED_COUNT")]
pub const fn sdio_rw_extended_count(x: u32) -> u32 {
    x & 0x1ff
}

#[doc(alias = "SDIO_RW_EXTENDED_ADDR")]
pub const fn sdio_rw_extended_addr(x: u32) -> u32 {
    (x & 0x1ffff) << 9
}

pub const SDIO_RW_EXTENDED_FIXED: u32 = 0 << 26;
pub const SDIO_RW_EXTENDED_INCR: u32 = 1 << 26;
pub const SDIO_RW_EXTENDED_BYTES: u32 = 0 << 27;
pub const SDIO_RW_EXTENDED_BLOCKS: u32 = 1 << 27;

#[doc(alias = "SDIO_RW_EXTENDED_FUNC")]
pub const fn sdio_rw_extended_func(x: u32) -> u32 {
    (x & 7) << 28
}

pub const SDIO_RW_EXTENDED_READ: u32 = 0 << 31;
pub const SDIO_RW_EXTENDED_WRITE: u32 = 1 << 31;
pub const SDIO_BLOCK_SZ: u32 = 128;

/// Registers of function 0.
mod cccr {
    pub const REVISION: u32 = 0x00;
    pub const FUNC_ENABLE: u32 = 0x02;
    pub const FUNC_READY: u32 = 0x03;
    pub const IRQ_ENABLE: u32 = 0x04;
    pub const BUS_CONTROL: u32 = 0x07;
    pub const CAPS: u32 = 0x08;
    pub const CIS_POINTER: u32 = 0x09;
    pub const BLOCK_SIZE: u32 = 0x10;
    pub const POWER_CONTROL: u32 = 0x12;
    pub const FUNC1_BLOCK_SIZE: u32 = 0x110;
}

const CAPS_BLOCK_GAP_IRQ: u8 = 0x20;
const CAPS_LOW_SPEED: u8 = 0x40;
const CAPS_LOW_SPEED_4BIT: u8 = 0x80;

const CIS_MANFID: u8 = 0x20;
const CIS_FUNCE: u8 = 0x22;
const CIS_END: u8 = 0xff;

const BLOCK: usize = SDIO_BLOCK_SZ as usize;

/// Manufacturer and product.
#[doc(alias = "SdioManfid")]
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Manfid {
    pub code: u16,
    pub id: u16,
}

/// Card with its first function enabled.
#[doc(alias = "SdioCard")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Card {
    port: Port,
    rca: u16,
    manfid: Manfid,
    revision: u8,
    caps: u8,
}

fn check(response: Response) -> Result<u8, Error> {
    // The error flags of the R5 response.
    if response.word() >> 8 & 0xcf != 0 { Err(Error::CARD) } else { Ok(response.word() as u8) }
}

impl Card {
    #[doc(alias = "sdioCardInit")]
    pub fn init(host: &impl Host, port: u8) -> Result<Self, Error> {
        let mut card = Self {
            // The standard clock for identification.
            port: Port { clock: select_clock(400_000), num: port, width: 1 },
            rca: 0,
            manfid: Manfid::default(),
            revision: 0,
            caps: 0,
        };

        // A card that an earlier program used answers at once, and may have interrupts enabled.
        match card.read_byte(host, cccr::IRQ_ENABLE) {
            Ok(0) => {}
            Ok(_) => card.write_direct(host, 0, cccr::IRQ_ENABLE, &[0])?,
            Err(_) => card.boot(host)?,
        }

        card.revision = card.read_byte(host, cccr::REVISION)?;
        if card.revision & 0xf0 >= 0x10
            && let Ok(power) = card.read_byte(host, cccr::POWER_CONTROL)
            && power & 1 != 0
        {
            card.write_direct(host, 0, cccr::POWER_CONTROL, &[2])?;
        }

        card.caps = card.read_byte(host, cccr::CAPS)?;
        let mut max_speed = card.read_cis(host)?;
        card.port.width = 4;
        if card.caps & CAPS_LOW_SPEED != 0 {
            max_speed = 400_000;
            if card.caps & CAPS_LOW_SPEED_4BIT == 0 {
                card.port.width = 1;
            }
        }
        if max_speed == 0 {
            return Err(Error::CARD);
        }
        card.port.clock = select_clock(max_speed);

        // No pull-up for card detection.
        let bus_control = 0x80 | if card.port.width == 4 { 0x02 } else { 0 };
        card.write_direct(host, 0, cccr::BUS_CONTROL, &[bus_control])?;
        // The controller does not support interrupts between the blocks of 4-bit transfers.
        card.caps &= !CAPS_BLOCK_GAP_IRQ;
        card.write_direct(host, 0, cccr::CAPS, &[card.caps])?;

        let block_size = (BLOCK as u16).to_le_bytes();
        card.write_direct(host, 0, cccr::BLOCK_SIZE, &block_size)?;
        card.write_direct(host, 0, cccr::FUNC1_BLOCK_SIZE, &block_size)?;
        card.write_direct(host, 0, cccr::FUNC_ENABLE, &[1 << 1])?;
        while card.read_byte(host, cccr::FUNC_READY)? & 1 << 1 == 0 {
            host.sleep_us(1000);
        }
        Ok(card)
    }

    fn boot(&mut self, host: &impl Host) -> Result<(), Error> {
        let command = |cmd, arg| host.transact(self.port, cmd, arg, Data::None);
        // Only SPI mode should need this, but without it the card does not answer after a reset.
        command(SDIO_CMD_GO_IDLE, 0)?;
        command(SDIO_CMD_SEND_OP_COND, 0)?;
        loop {
            let ocr = command(SDIO_CMD_SEND_OP_COND, 1 << 20)?.word();
            host.sleep_us(10_000);
            if ocr & 1 << 31 != 0 {
                break;
            }
        }
        let address = command(SDIO_CMD_GET_RELATIVE_ADDR, 0)?.word() & 0xffff_0000;
        command(SDIO_CMD_SELECT_CARD, address)?;
        self.rca = (address >> 16) as u16;
        Ok(())
    }

    /// Reads the card information. Returns the maximum speed in bits per second.
    fn read_cis(&mut self, host: &impl Host) -> Result<u32, Error> {
        let mut pointer = [0; 4];
        self.read_direct(host, 0, cccr::CIS_POINTER, &mut pointer[..3])?;
        let mut addr = u32::from_le_bytes(pointer);
        let mut max_speed = 0;
        loop {
            let mut tuple = [0; 2];
            self.read_direct(host, 0, addr, &mut tuple)?;
            addr += 2;
            let [id, len] = tuple;
            let mut data = [0; 4];
            match id {
                CIS_END => return Ok(max_speed),
                CIS_MANFID => {
                    self.read_direct(host, 0, addr, &mut data)?;
                    let [c0, c1, i0, i1] = data;
                    self.manfid = Manfid {
                        code: u16::from_le_bytes([c0, c1]),
                        id: u16::from_le_bytes([i0, i1]),
                    };
                }
                CIS_FUNCE => {
                    self.read_direct(host, 0, addr, &mut data)?;
                    // Type 0 describes function 0.
                    if data[0] == 0 {
                        max_speed = decode_tran_speed(data[3]);
                    }
                }
                _ => {}
            }
            addr += u32::from(len);
        }
    }

    #[cfg(test)]
    pub(crate) fn fake(manfid: Manfid) -> Self {
        Self { port: Port { clock: 0, num: 0, width: 4 }, rca: 1, manfid, revision: 0x11, caps: 0 }
    }

    pub fn port(&self) -> Port {
        self.port
    }

    pub fn rca(&self) -> u16 {
        self.rca
    }

    pub fn manfid(&self) -> Manfid {
        self.manfid
    }

    pub fn revision(&self) -> u8 {
        self.revision
    }

    pub fn caps(&self) -> u8 {
        self.caps
    }

    /// Switches the interrupt of a function (1 to 7).
    #[doc(alias = "sdioCardSetIrqEnable")]
    pub fn set_irq_enable(&self, host: &impl Host, func: u32, enable: bool) -> Result<(), Error> {
        if !(1..8).contains(&func) {
            return Err(Error::INVALID_REQUEST);
        }
        let old = self.read_byte(host, cccr::IRQ_ENABLE)?;
        let mut new = if enable { old | 1 << func | 1 } else { old & !(1 << func) };
        if new == 1 {
            new = 0;
        }
        self.write_direct(host, 0, cccr::IRQ_ENABLE, &[new])
    }

    fn read_byte(&self, host: &impl Host, addr: u32) -> Result<u8, Error> {
        let mut byte = [0];
        self.read_direct(host, 0, addr, &mut byte)?;
        Ok(byte[0])
    }

    /// Reads registers one by one.
    #[doc(alias = "sdioCardReadDirect")]
    pub fn read_direct(
        &self,
        host: &impl Host,
        func: u32,
        addr: u32,
        out: &mut [u8],
    ) -> Result<(), Error> {
        for (addr, byte) in (addr..).zip(out) {
            let arg = sdio_rw_direct_addr(addr) | sdio_rw_direct_func(func);
            *byte = check(host.transact(self.port, SDIO_CMD_RW_DIRECT, arg, Data::None)?)?;
        }
        Ok(())
    }

    #[doc(alias = "sdioCardWriteDirect")]
    pub fn write_direct(
        &self,
        host: &impl Host,
        func: u32,
        addr: u32,
        data: &[u8],
    ) -> Result<(), Error> {
        for (addr, byte) in (addr..).zip(data) {
            let arg = sdio_rw_direct_data((*byte).into())
                | sdio_rw_direct_addr(addr)
                | sdio_rw_direct_func(func)
                | SDIO_RW_DIRECT_WRITE;
            check(host.transact(self.port, SDIO_CMD_RW_DIRECT, arg, Data::None)?)?;
        }
        Ok(())
    }

    /// Reads from consecutive addresses in one transfer. The size has to be under
    /// [`SDIO_BLOCK_SZ`] or a multiple of it.
    #[doc(alias = "sdioCardReadExtended")]
    pub fn read_extended(
        &self,
        host: &impl Host,
        func: u32,
        addr: u32,
        out: &mut [u8],
    ) -> Result<(), Error> {
        let (block_size, mode) = extended_mode(out.len())?;
        let arg = sdio_rw_extended_addr(addr)
            | sdio_rw_extended_func(func)
            | SDIO_RW_EXTENDED_INCR
            | SDIO_RW_EXTENDED_READ
            | mode;
        let cmd = extended_cmd(out.len(), TMIO_CMD_TX_READ);
        let data = Data::Read { buffer: out, block_size };
        check(host.transact(self.port, cmd, arg, data)?)?;
        Ok(())
    }

    /// Writes to consecutive addresses, with the same limits as [`Self::read_extended`].
    #[doc(alias = "sdioCardWriteExtended")]
    pub fn write_extended(
        &self,
        host: &impl Host,
        func: u32,
        addr: u32,
        data: &[u8],
    ) -> Result<(), Error> {
        let (block_size, mode) = extended_mode(data.len())?;
        let arg = sdio_rw_extended_addr(addr)
            | sdio_rw_extended_func(func)
            | SDIO_RW_EXTENDED_INCR
            | SDIO_RW_EXTENDED_WRITE
            | mode;
        let cmd = extended_cmd(data.len(), TMIO_CMD_TX_WRITE);
        let data = Data::Write { buffer: data, block_size };
        check(host.transact(self.port, cmd, arg, data)?)?;
        Ok(())
    }
}

/// Block size, and the argument bits for the amount of data.
fn extended_mode(size: usize) -> Result<(usize, u32), Error> {
    let blocks = size / BLOCK;
    if size < BLOCK && size != 0 {
        Ok((size, SDIO_RW_EXTENDED_BYTES | sdio_rw_extended_count(size as u32)))
    } else if size.is_multiple_of(BLOCK) && (1..0x200).contains(&blocks) {
        Ok((BLOCK, SDIO_RW_EXTENDED_BLOCKS | sdio_rw_extended_count(blocks as u32)))
    } else {
        Err(Error::INVALID_REQUEST)
    }
}

fn extended_cmd(size: usize, direction: u32) -> u32 {
    let multi = if size > BLOCK { TMIO_CMD_TX_MULTI } else { 0 };
    SDIO_CMD_RW_EXTENDED | direction | multi
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tmio::fake::FakeHost;
    use std::{cell::RefCell, vec};

    /// Card with registers and the CIS at 0x1000. It needs to be booted when `booted` is false.
    fn card_memory() -> vec::Vec<u8> {
        let mut m = vec![0; 0x1100];
        m[..0x14].copy_from_slice(&[
            0x11, 0, 0, 2, 0, 0, 0, 0, 0x3f, 0x00, 0x10, 0, 0, 0, 0, 0, 0, 0, 1, 0,
        ]);
        m[0x1000..0x1010].copy_from_slice(&[
            0x20, 4, 0x71, 0x02, 0x01, 0x02, 0x22, 4, 0, 0x80, 0, 0x32, 0x13, 0, 0xff, 0,
        ]);
        m
    }

    #[test]
    fn boots_and_configures_the_card() {
        let memory = RefCell::new(card_memory());
        let selected = RefCell::new(false);
        let host = FakeHost::new(|cmd, arg, _| {
            Ok(match cmd {
                5 => [0x8000_0000, 0, 0, 0],
                3 => [0x0001_0000, 0, 0, 0],
                7 => {
                    *selected.borrow_mut() = true;
                    [0; 4]
                }
                52 if !*selected.borrow() => return Err(Error(TMIO_STAT_CMD_TIMEOUT)),
                52 => {
                    let addr = (arg >> 9 & 0x1ffff) as usize;
                    if arg >> 31 != 0 {
                        memory.borrow_mut()[addr] = arg as u8;
                    }
                    [memory.borrow()[addr].into(), 0, 0, 0]
                }
                _ => [0; 4],
            })
        });
        // The simulated card is ready at once, so keep the register that says so.
        let card = Card::init(&host, 0).unwrap();
        assert_eq!(card.manfid(), Manfid { code: 0x0271, id: 0x0201 });
        assert_eq!((card.rca(), card.revision(), card.caps()), (1, 0x11, 0x1f));
        assert_eq!(card.port(), Port { clock: 0, num: 0, width: 4 });
        {
            let m = memory.borrow();
            assert_eq!((m[2], m[7], m[8], m[0x12]), (2, 0x82, 0x1f, 2));
            assert_eq!((&m[0x10..0x12], &m[0x110..0x112]), (&[128, 0][..], &[128, 0][..]));
        }

        card.set_irq_enable(&host, 1, true).unwrap();
        assert_eq!(memory.borrow()[4], 3);
        card.set_irq_enable(&host, 1, false).unwrap();
        assert_eq!(memory.borrow()[4], 0);
        assert_eq!(card.set_irq_enable(&host, 0, true), Err(Error::INVALID_REQUEST));
    }

    #[test]
    fn extended_transfers() {
        let host = FakeHost::new(|_, _, data| {
            if let Data::Read { buffer, .. } = data {
                buffer.fill(0xaa);
            }
            Ok([0x1000, 0, 0, 0])
        });
        let card = Card {
            port: Port { clock: 0, num: 0, width: 4 },
            rca: 1,
            manfid: Manfid::default(),
            revision: 0,
            caps: 0,
        };
        let mut buffer = [0; 256];
        card.read_extended(&host, 1, 0x800, &mut buffer).unwrap();
        assert_eq!(buffer, [0xaa; 256]);
        card.write_extended(&host, 1, 0x474, &buffer[..4]).unwrap();
        assert_eq!(*host.log.borrow(), [(53, 0x1c10_0002), (53, 0x9408_e804)]);
        let odd = card.read_extended(&host, 1, 0, &mut buffer[..129]);
        assert_eq!(odd, Err(Error::INVALID_REQUEST));

        let failing = FakeHost::new(|_, _, _| Ok([0x4000, 0, 0, 0]));
        assert_eq!(card.read_direct(&failing, 0, 0, &mut buffer[..1]), Err(Error::CARD));
    }
}
