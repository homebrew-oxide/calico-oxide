// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! SD and MMC cards.

use crate::tmio::*;

pub const SDMMC_CMD_GO_IDLE: u32 = tmio_cmd_index(0) | TMIO_CMD_RESP_NONE;
pub const SDMMC_CMD_SEND_OP_COND: u32 = tmio_cmd_index(1) | TMIO_CMD_RESP_48_NOCRC;
pub const SDMMC_CMD_ALL_GET_CID: u32 = tmio_cmd_index(2) | TMIO_CMD_RESP_136;
pub const SDMMC_CMD_MMC_SET_RELATIVE_ADDR: u32 = tmio_cmd_index(3) | TMIO_CMD_RESP_48;
pub const SDMMC_CMD_SD_GET_RELATIVE_ADDR: u32 = tmio_cmd_index(3) | TMIO_CMD_RESP_48;
pub const SDMMC_CMD_MMC_SWITCH: u32 = tmio_cmd_index(6) | TMIO_CMD_RESP_48_BUSY;
pub const SDMMC_CMD_SELECT_CARD: u32 = tmio_cmd_index(7) | TMIO_CMD_RESP_48_BUSY;
pub const SDMMC_CMD_SET_IF_COND: u32 = tmio_cmd_index(8) | TMIO_CMD_RESP_48;
pub const SDMMC_CMD_GET_CSD: u32 = tmio_cmd_index(9) | TMIO_CMD_RESP_136;
pub const SDMMC_CMD_GET_STATUS: u32 = tmio_cmd_index(13) | TMIO_CMD_RESP_48;
pub const SDMMC_CMD_SET_BLOCKLEN: u32 = tmio_cmd_index(16) | TMIO_CMD_RESP_48;
pub const SDMMC_CMD_READ_MULTIPLE_BLOCK: u32 =
    tmio_cmd_index(18) | TMIO_CMD_RESP_48 | TMIO_CMD_TX | TMIO_CMD_TX_READ | TMIO_CMD_TX_MULTI;
pub const SDMMC_CMD_WRITE_MULTIPLE_BLOCK: u32 =
    tmio_cmd_index(25) | TMIO_CMD_RESP_48 | TMIO_CMD_TX | TMIO_CMD_TX_WRITE | TMIO_CMD_TX_MULTI;
pub const SDMMC_CMD_APP_CMD: u32 = tmio_cmd_index(55) | TMIO_CMD_RESP_48;
pub const SDMMC_ACMD_SET_BUS_WIDTH: u32 = tmio_cmd_index(6) | TMIO_CMD_TYPE_ACMD | TMIO_CMD_RESP_48;
pub const SDMMC_ACMD_SEND_OP_COND: u32 =
    tmio_cmd_index(41) | TMIO_CMD_TYPE_ACMD | TMIO_CMD_RESP_48_NOCRC;
pub const SDMMC_ACMD_SET_CLR_CARD_DETECT: u32 =
    tmio_cmd_index(42) | TMIO_CMD_TYPE_ACMD | TMIO_CMD_RESP_48;
pub const SDMMC_ACMD_GET_SCR: u32 =
    tmio_cmd_index(51) | TMIO_CMD_TYPE_ACMD | TMIO_CMD_RESP_48 | TMIO_CMD_TX | TMIO_CMD_TX_READ;

#[doc(alias = "SDMMC_CMD_MMC_SWITCH_ARG")]
pub const fn sdmmc_cmd_mmc_switch_arg(access: u32, index: u32, value: u32) -> u32 {
    ((value & 0xff) << 8) | ((index & 0xff) << 16) | ((access & 3) << 24)
}

pub const SDMMC_SECTOR_SZ: u32 = 512;

calico_abi::c_enum! {
    pub enum SdmmcType {
        Invalid = 0,
        Mmc = 1,
        SdV1 = 2,
        SdV2Sdsc = 3,
        SdV2Sdhc = 4,
    }
}

/// State of a card that a program leaves for the next one.
#[doc(alias = "SdmmcFrozenState")]
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
#[repr(C)]
pub struct FrozenState {
    pub cid: Response,
    pub csd: Response,
    pub ocr: u32,
    pub scr_hi_be: u32,
    pub scr_lo_be: u32,
    pub rca: u16,
    pub is_mmc: u16,
    pub is_sdhc: u16,
    pub is_sd: u16,
    pub unknown: u32,
    pub csr: u32,
    pub tmio_clkctl: u16,
    pub tmio_option: u16,
    pub is_ejected: u16,
    pub tmio_port: u16,
}
const _: () = assert!(
    size_of::<FrozenState>() == 0x44
        && core::mem::offset_of!(FrozenState, rca) == 0x2c
        && core::mem::offset_of!(FrozenState, tmio_clkctl) == 0x3c
);

/// The card is ready for data and reports no errors.
const CSR_STATE_TRANSFER: u32 = 4;
const CSR_ERRORS: u32 = 0xf9ff_0008;

const SCR_HAS_4BIT: u32 = 1 << (48 - 32 + 2);
const OCR_VOLTAGE: u32 = 1 << 20;
const OCR_HIGH_CAPACITY: u32 = 1 << 30;
const OCR_READY: u32 = 1 << 31;

const fn num_sectors(csd: Response, is_mmc: bool) -> u32 {
    let csd = csd.0;
    let (size, shift) = if !is_mmc && csd[3] >> 30 == 1 {
        (csd[1] >> 16 | (csd[2] & 0x3f) << 16, 10)
    } else {
        let block_len = csd[2] >> 16 & 0xf;
        let mult = csd[1] >> 15 & 7;
        (csd[1] >> 30 | (csd[2] & 0x3ff) << 2, block_len as i32 + 2 + mult as i32 - 9)
    };
    if shift >= 0 { (size + 1) << shift } else { (size + 1) >> -shift }
}

/// Card that is ready to transfer sectors.
#[doc(alias = "SdmmcCard")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Card {
    port: Port,
    kind: SdmmcType,
    rca: u16,
    cid: Response,
    csd: Response,
    ocr: u32,
    scr_hi: u32,
    num_sectors: u32,
}

impl Card {
    /// Identifies the card at a port and prepares it for transfers.
    #[doc(alias = "sdmmcCardInit")]
    pub fn init(host: &impl Host, port: u8, mut is_mmc: bool) -> Result<Self, Error> {
        let mut card = Self {
            // The standard clock for identification.
            port: Port { clock: select_clock(400_000), num: port, width: 1 },
            kind: SdmmcType::Invalid,
            rca: 0,
            cid: Response::default(),
            csd: Response::default(),
            ocr: 0,
            scr_hi: 0,
            num_sectors: 0,
        };
        card.command(host, SDMMC_CMD_GO_IDLE, 0)?;

        let mut is_v2 = false;
        if !is_mmc && let Ok(response) = card.command(host, SDMMC_CMD_SET_IF_COND, 0x1aa) {
            if response.word() & 0xfff != 0x1aa {
                return Err(Error::CARD);
            }
            is_v2 = true;
        }

        let voltage = OCR_VOLTAGE | if is_v2 { OCR_HIGH_CAPACITY } else { 0 };
        card.ocr = loop {
            let ocr = if is_mmc {
                card.command(host, SDMMC_CMD_SEND_OP_COND, voltage)?.word()
            } else {
                match card.command(host, SDMMC_ACMD_SEND_OP_COND, voltage) {
                    Ok(response) => response.word(),
                    Err(error) if is_v2 => return Err(error),
                    Err(_) => {
                        is_mmc = true;
                        0
                    }
                }
            };
            if ocr & OCR_READY != 0 {
                break ocr;
            }
        };
        card.kind = match (is_mmc, is_v2) {
            (true, _) => SdmmcType::Mmc,
            (_, false) => SdmmcType::SdV1,
            _ if card.ocr & OCR_HIGH_CAPACITY == 0 => SdmmcType::SdV2Sdsc,
            _ => SdmmcType::SdV2Sdhc,
        };

        card.cid = card.command(host, SDMMC_CMD_ALL_GET_CID, 0)?;
        if is_mmc {
            card.rca = 1;
            card.command(host, SDMMC_CMD_MMC_SET_RELATIVE_ADDR, card.address())?;
        } else {
            let response = card.command(host, SDMMC_CMD_SD_GET_RELATIVE_ADDR, 0)?;
            card.rca = (response.word() >> 16) as u16;
        }

        card.csd = card.command(host, SDMMC_CMD_GET_CSD, card.address())?;
        card.num_sectors = num_sectors(card.csd, is_mmc);
        card.port.clock =
            TMIO_CLKCTL_AUTO as u16 | select_clock(decode_tran_speed(card.csd.0[3] as u8));

        card.command(host, SDMMC_CMD_SELECT_CARD, card.address())?;
        card.command(host, SDMMC_CMD_SET_BLOCKLEN, SDMMC_SECTOR_SZ)?;

        if is_mmc {
            if card.csd.0[3] >> 26 & 0xf >= 4 {
                let arg = sdmmc_cmd_mmc_switch_arg(3, 183, 1);
                card.command(host, SDMMC_CMD_MMC_SWITCH, arg)?;
                card.port.width = 4;
                card.scr_hi = SCR_HAS_4BIT;
            }
        } else {
            card.command(host, SDMMC_ACMD_SET_CLR_CARD_DETECT, 0)?;
            card.command(host, SDMMC_ACMD_SET_BUS_WIDTH, 0)?;

            let mut scr = [0; 8];
            let data = Data::Read { buffer: &mut scr, block_size: 8 };
            card.transact(host, SDMMC_ACMD_GET_SCR, 0, data)?;
            card.scr_hi = u32::from_be_bytes([scr[0], scr[1], scr[2], scr[3]]);
            if card.scr_hi & SCR_HAS_4BIT != 0 {
                card.command(host, SDMMC_ACMD_SET_BUS_WIDTH, 2)?;
                card.port.width = 4;
            }
        }
        Ok(card)
    }

    /// Takes over a card that an earlier program prepared.
    #[doc(alias = "sdmmcCardInitFromState")]
    pub fn from_state(host: &impl Host, state: &FrozenState) -> Result<Self, Error> {
        if state.cid.0[0] == 0 {
            return Err(Error::INVALID_REQUEST);
        }
        let kind = if state.is_mmc != 0 {
            SdmmcType::Mmc
        } else if state.is_sdhc != 0 {
            SdmmcType::SdV2Sdhc
        } else if state.is_sd != 0 {
            // The state does not tell the two other kinds apart.
            SdmmcType::SdV1
        } else {
            return Err(Error::INVALID_REQUEST);
        };
        let csd = Response(shift_up(state.csd.0));
        let one_line = state.tmio_option & TMIO_OPTION_BUS_WIDTH1 as u16 != 0;
        let card = Self {
            port: Port {
                clock: TMIO_CLKCTL_AUTO as u16 | state.tmio_clkctl & 0xff,
                num: (state.tmio_port & 1) as u8,
                width: if one_line { 1 } else { 4 },
            },
            kind,
            rca: state.rca,
            cid: state.cid,
            csd,
            ocr: state.ocr,
            scr_hi: u32::from_be(state.scr_hi_be),
            num_sectors: num_sectors(csd, state.is_mmc != 0),
        };
        let csr = card.status(host)?;
        if csr >> 9 & 0xf != CSR_STATE_TRANSFER || csr & CSR_ERRORS != 0 {
            return Err(Error::CARD);
        }
        Ok(card)
    }

    /// Describes the card for the next program.
    #[doc(alias = "sdmmcCardDumpState")]
    pub fn state(&self, host: &impl Host) -> FrozenState {
        let c = self.csd.0;
        let width =
            if self.port.width == 1 { TMIO_OPTION_BUS_WIDTH1 } else { TMIO_OPTION_BUS_WIDTH4 };
        FrozenState {
            cid: self.cid,
            csd: Response([
                c[0] >> 8 | c[1] << 24,
                c[1] >> 8 | c[2] << 24,
                c[2] >> 8 | c[3] << 24,
                c[3] >> 8,
            ]),
            ocr: self.ocr,
            scr_hi_be: self.scr_hi.to_be(),
            scr_lo_be: 0,
            rca: self.rca,
            is_mmc: (self.kind == SdmmcType::Mmc).into(),
            is_sdhc: (self.kind == SdmmcType::SdV2Sdhc).into(),
            is_sd: (self.kind as u32 >= SdmmcType::SdV1 as u32).into(),
            unknown: 0,
            csr: self.status(host).unwrap_or(0),
            tmio_clkctl: TMIO_CLKCTL_ENABLE as u16 | self.port.clock & 0xff,
            tmio_option: (tmio_option_timeout(14) | TMIO_OPTION_NO_C2 | width) as u16,
            is_ejected: 0,
            tmio_port: self.port.num.into(),
        }
    }

    pub fn port(&self) -> Port {
        self.port
    }

    pub fn kind(&self) -> SdmmcType {
        self.kind
    }

    pub fn cid(&self) -> Response {
        self.cid
    }

    pub fn csd(&self) -> Response {
        self.csd
    }

    pub fn ocr(&self) -> u32 {
        self.ocr
    }

    pub fn num_sectors(&self) -> u32 {
        self.num_sectors
    }

    /// The argument that selects a range of sectors. Cards below SDHC count in bytes.
    pub fn sector_arg(&self, first: u32, count: u32) -> Result<u32, Error> {
        let fits = first < self.num_sectors && count <= self.num_sectors - first;
        if count == 0 || !fits {
            return Err(Error::INVALID_REQUEST);
        }
        let high_capacity = self.kind == SdmmcType::SdV2Sdhc;
        Ok(if high_capacity { first } else { first.wrapping_mul(SDMMC_SECTOR_SZ) })
    }

    /// Reads as many sectors as fit into the buffer, which has to be a multiple of their size.
    #[doc(alias = "sdmmcCardReadSectors")]
    pub fn read_sectors(
        &self,
        host: &impl Host,
        first: u32,
        buffer: &mut [u8],
    ) -> Result<(), Error> {
        let arg = self.sector_arg(first, (buffer.len() / SECTOR) as u32)?;
        let data = Data::Read { buffer, block_size: SECTOR };
        self.transact(host, SDMMC_CMD_READ_MULTIPLE_BLOCK, arg, data)?;
        Ok(())
    }

    #[doc(alias = "sdmmcCardWriteSectors")]
    pub fn write_sectors(&self, host: &impl Host, first: u32, buffer: &[u8]) -> Result<(), Error> {
        let arg = self.sector_arg(first, (buffer.len() / SECTOR) as u32)?;
        let data = Data::Write { buffer, block_size: SECTOR };
        self.transact(host, SDMMC_CMD_WRITE_MULTIPLE_BLOCK, arg, data)?;
        Ok(())
    }

    fn address(&self) -> u32 {
        u32::from(self.rca) << 16
    }

    fn status(&self, host: &impl Host) -> Result<u32, Error> {
        Ok(self.command(host, SDMMC_CMD_GET_STATUS, self.address())?.word())
    }

    fn command(&self, host: &impl Host, cmd: u32, arg: u32) -> Result<Response, Error> {
        self.transact(host, cmd, arg, Data::None)
    }

    fn transact(
        &self,
        host: &impl Host,
        cmd: u32,
        arg: u32,
        data: Data<'_>,
    ) -> Result<Response, Error> {
        if cmd & TMIO_CMD_TYPE_ACMD != 0 {
            host.transact(self.port, SDMMC_CMD_APP_CMD, self.address(), Data::None)?;
        }
        host.transact(self.port, cmd, arg, data)
    }
}

const SECTOR: usize = SDMMC_SECTOR_SZ as usize;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tmio::fake::FakeHost;
    use std::{cell::Cell, vec};

    const CSD_V2: [u32; 4] = [0, 0x3b37_7f80, 0x5b59_0000, 0x400e_0032];

    #[test]
    fn capacities() {
        // 8 GB SDHC card: C_SIZE 0x3b37.
        assert_eq!(num_sectors(Response(CSD_V2), false), (0x3b37 + 1) * 1024);
        // 1 GB card: READ_BL_LEN 10, C_SIZE 0xf22, C_SIZE_MULT 7.
        let csd = [0, 0x8003_8000, 0x005a_03c8, 0x002e_0032];
        assert_eq!(num_sectors(Response(csd), false), 0xf23 << 10);
        // Small MMC: READ_BL_LEN 0, C_SIZE_MULT 0.
        assert_eq!(num_sectors(Response([0, 0xc000_0000, 3, 0]), true), 16 >> 7);
    }

    #[test]
    fn identifies_an_sdhc_card() {
        let polls = Cell::new(0);
        let host = FakeHost::new(|cmd, _, data| {
            Ok(match (cmd, data) {
                (8, _) => [0x1aa, 0, 0, 0],
                (41, _) => {
                    polls.set(polls.get() + 1);
                    [if polls.get() < 3 { 0 } else { 0xc010_0000 }, 0, 0, 0]
                }
                (2, _) => [1, 2, 3, 4],
                (3, _) => [0xb368_0500, 0, 0, 0],
                (9, _) => CSD_V2,
                (51, Data::Read { buffer, .. }) => {
                    buffer.copy_from_slice(&[0x02, 0x35, 0x80, 0, 0, 0, 0, 0]);
                    [0; 4]
                }
                _ => [0; 4],
            })
        });
        let card = Card::init(&host, 0, false).unwrap();
        assert_eq!(
            *host.log.borrow(),
            vec![
                (0, 0),
                (8, 0x1aa),
                (55, 0),
                (41, 0x4010_0000),
                (55, 0),
                (41, 0x4010_0000),
                (55, 0),
                (41, 0x4010_0000),
                (2, 0),
                (3, 0),
                (9, 0xb368_0000),
                (7, 0xb368_0000),
                (16, 512),
                (55, 0xb368_0000),
                (42, 0),
                (55, 0xb368_0000),
                (6, 0),
                (55, 0xb368_0000),
                (51, 0),
                (55, 0xb368_0000),
                (6, 2),
            ]
        );
        assert_eq!(card.kind(), SdmmcType::SdV2Sdhc);
        assert_eq!(card.port(), Port { clock: 0x200, num: 0, width: 4 });
        assert_eq!(card.scr_hi, 0x0235_8000);
        assert_eq!(card.sector_arg(7, 1), Ok(7));
        assert_eq!(card.sector_arg(card.num_sectors() - 1, 2), Err(Error::INVALID_REQUEST));
        assert_eq!(card.sector_arg(card.num_sectors(), 0), Err(Error::INVALID_REQUEST));
    }

    #[test]
    fn falls_back_to_mmc() {
        let host = FakeHost::new(|cmd, _, _| match cmd {
            8 | 55 => Err(Error(TMIO_STAT_CMD_TIMEOUT)),
            1 => Ok([0x8010_0000, 0, 0, 0]),
            9 => Ok([0, 0x8003_8000, 0x005a_03c8, 0x102e_002a]),
            _ => Ok([0; 4]),
        });
        let card = Card::init(&host, 1, false).unwrap();
        assert_eq!((card.kind(), card.rca, card.port().width), (SdmmcType::Mmc, 1, 4));
        assert_eq!(card.sector_arg(3, 1), Ok(3 * 512));
        assert_eq!(host.log.borrow().last(), Some(&(6, 0x03b7_0100)));
    }

    #[test]
    fn state_survives_a_restart() {
        let host = FakeHost::new(|cmd, _, _| {
            Ok(match cmd {
                1 => [0x8010_0000, 0, 0, 0],
                2 => [1, 2, 3, 4],
                9 => [0x4433_2200, 0x8003_8000, 0x005a_03c8, 0x102e_002a],
                13 => [4 << 9, 0, 0, 0],
                _ => [0; 4],
            })
        });
        let card = Card::init(&host, 1, true).unwrap();
        let state = card.state(&host);
        assert_eq!((state.is_mmc, state.is_sdhc, state.is_sd), (1, 0, 0));
        assert_eq!((state.csr, state.tmio_clkctl, state.tmio_option), (0x800, 0x100, 0x40e0));
        assert_eq!(state.scr_hi_be.to_be(), SCR_HAS_4BIT);
        assert_eq!(Card::from_state(&host, &state), Ok(card));

        let failing = FakeHost::new(|_, _, _| Ok([4 << 9 | 1 << 31, 0, 0, 0]));
        assert_eq!(Card::from_state(&failing, &state), Err(Error::CARD));
        let empty = FrozenState::default();
        assert_eq!(Card::from_state(&host, &empty), Err(Error::INVALID_REQUEST));
    }
}
