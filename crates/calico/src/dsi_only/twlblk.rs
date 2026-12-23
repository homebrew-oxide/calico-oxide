// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

use super::tmio::{Fifo, SDMC, Transfer, setup_dma};
use crate::{aes, sync::Mutex};
use calico_abi::{aes::*, blk::*, mm_env::MM_ENV_TWL_NAND_INFO, ndma::*};
use calico_dev::{
    sdmmc::{Card, FrozenState, SDMMC_CMD_READ_MULTIPLE_BLOCK, SDMMC_CMD_WRITE_MULTIPLE_BLOCK},
    tmio::Error,
};
use calico_hw::{
    bios,
    cell::IrqCell,
    mem::{Shared, TRANSFER},
    ndma::{self, NdmaTiming},
    regs::*,
    shared_field,
};

const SECTOR: usize = BLK_SECTOR_SZ as usize;

/// Left behind by the system menu.
// SAFETY: the memory map reserves this address for the structure, which only has integer fields.
#[allow(unsafe_code)]
const NAND_STATE: Shared<FrozenState> = unsafe { Shared::at(MM_ENV_TWL_NAND_INFO) };

static SD: Mutex<Option<Card>> = Mutex::new(None);
static NAND: Mutex<Option<Nand>> = Mutex::new(None);
static NAND_KEY_WORD: IrqCell<Option<u32>> = IrqCell::new(None);

#[derive(Clone, Copy)]
struct Nand {
    card: Card,
    /// Counter of the first sector.
    iv: AesBlock,
}

fn publish_size(dev: BlkDevice, card: &Card) {
    shared_field!(TRANSFER, blkdev_sector_count[dev as usize]).write(card.num_sectors());
}

pub fn init() -> bool {
    SDMC.init()
}

pub fn set_nand_key_word(word: u32) {
    NAND_KEY_WORD.with(|w| *w = Some(word));
}

pub fn has_nand_key() -> bool {
    NAND_KEY_WORD.with(|w| w.is_some())
}

fn with_sd<R>(f: impl FnOnce(&Card) -> Result<R, Error>) -> Result<R, Error> {
    f(SD.lock().as_ref().ok_or(Error::INVALID_REQUEST)?)
}

fn with_nand<R>(f: impl FnOnce(&Nand) -> Result<R, Error>) -> Result<R, Error> {
    f(NAND.lock().as_ref().ok_or(Error::INVALID_REQUEST)?)
}

pub fn sd_init() -> Result<(), Error> {
    let mut sd = SD.lock();
    if sd.is_none() {
        let card = Card::init(&SDMC, 0, false)?;
        publish_size(BlkDevice::TwlSdCard, &card);
        *sd = Some(card);
    }
    Ok(())
}

pub fn sd_read_sectors(first: u32, buffer: &mut [u8]) -> Result<(), Error> {
    with_sd(|card| card.read_sectors(&SDMC, first, buffer))
}

pub fn sd_write_sectors(first: u32, buffer: &[u8]) -> Result<(), Error> {
    with_sd(|card| card.write_sectors(&SDMC, first, buffer))
}

pub fn nand_init() -> Result<(), Error> {
    let mut nand = NAND.lock();
    if nand.is_none() {
        let card = match Card::from_state(&SDMC, &NAND_STATE.read()) {
            Ok(card) => card,
            Err(_) => {
                let card = Card::init(&SDMC, 1, true)?;
                NAND_STATE.write(card.state(&SDMC));
                card
            }
        };
        publish_size(BlkDevice::TwlNand, &card);

        let mut cid = [0; 16];
        for (bytes, word) in cid.as_chunks_mut().0.iter_mut().zip(card.cid().0) {
            *bytes = word.to_le_bytes();
        }
        let digest = bios::sha1(&cid);
        let iv = AesBlock(core::array::from_fn(|i| {
            u32::from_le_bytes(core::array::from_fn(|j| digest[i * 4 + j]))
        }));
        *nand = Some(Nand { card, iv });
    }
    Ok(())
}

pub fn nand_read_sectors(first: u32, buffer: &mut [u8]) -> Result<(), Error> {
    with_nand(|nand| nand.card.read_sectors(&SDMC, first, buffer))
}

pub fn nand_write_sectors(first: u32, buffer: &[u8]) -> Result<(), Error> {
    with_nand(|nand| nand.card.write_sectors(&SDMC, first, buffer))
}

const MAX_AES_BYTES: usize = AES_MAX_PAYLOAD_SZ as usize / SECTOR * SECTOR;

pub fn nand_read_sectors_aes(first: u32, buffer: &mut [u8]) -> Result<(), Error> {
    let addr = check_aes_buffer(buffer)?;
    with_nand(|nand| {
        // SAFETY: the buffer stays borrowed until the transfers end.
        #[allow(unsafe_code)]
        unsafe {
            aes_sectors(nand, first, addr, buffer.len(), Direction::Read)
        }
    })
}

pub fn nand_write_sectors_aes(first: u32, buffer: &[u8]) -> Result<(), Error> {
    let addr = check_aes_buffer(buffer)?;
    with_nand(|nand| {
        // SAFETY: the buffer stays borrowed until the transfers end, which only read it.
        #[allow(unsafe_code)]
        unsafe {
            aes_sectors(nand, first, addr, buffer.len(), Direction::Write)
        }
    })
}

fn check_aes_buffer(buffer: &[u8]) -> Result<u32, Error> {
    let addr = buffer.as_ptr() as usize;
    let fits = addr.is_multiple_of(4) && !buffer.is_empty() && buffer.len().is_multiple_of(SECTOR);
    if fits { Ok(addr as u32) } else { Err(Error::INVALID_REQUEST) }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Direction {
    Read,
    Write,
}

/// # Safety
///
/// The `len` bytes at `addr` have to be valid for the direction and belong to the caller.
#[allow(unsafe_code)]
unsafe fn aes_sectors(
    nand: &Nand,
    mut first: u32,
    addr: u32,
    len: usize,
    direction: Direction,
) -> Result<(), Error> {
    let key_word = NAND_KEY_WORD.with(|w| *w).ok_or(Error::INVALID_REQUEST)?;
    let mut done = 0;
    while done < len {
        let size = (len - done).min(MAX_AES_BYTES);
        let count = (size / SECTOR) as u32;
        let arg = nand.card.sector_arg(first, count)?;
        let engine = aes::lock();
        engine.set_slot_y_word(AesKeySlot::Nand, 3, key_word);
        let transfer =
            // SAFETY: the caller passes a valid buffer.
            unsafe { AesTransfer::new(engine, nand.iv, arg, addr + done as u32, count, direction) };
        let cmd = match direction {
            Direction::Read => SDMMC_CMD_READ_MULTIPLE_BLOCK,
            Direction::Write => SDMMC_CMD_WRITE_MULTIPLE_BLOCK,
        };
        let blocks = (SECTOR as u16, count as u16);
        SDMC.run(nand.card.port(), cmd, arg, blocks, Some(&mut Transfer::Aes(transfer)))?;
        first += count;
        done += size;
    }
    Ok(())
}

/// Channel between the AES engine and the card. It starts by hand for every piece of a sector,
/// because no channel can wait for two devices.
const CARD_DMA: usize = 2;
/// Channel between the AES engine and memory.
const MEMORY_DMA: usize = 3;

/// Data that passes the AES engine on its way.
pub struct AesTransfer {
    engine: aes::Engine,
    iv: AesBlock,
    addr: u32,
    sectors: u32,
    direction: Direction,
}

impl AesTransfer {
    /// # Safety
    ///
    /// The buffer at `addr` has to be valid for `sectors` in this direction and belong to the
    /// caller until the transfer ends.
    #[allow(unsafe_code)]
    unsafe fn new(
        engine: aes::Engine,
        mut iv: AesBlock,
        byte_addr: u32,
        addr: u32,
        sectors: u32,
        direction: Direction,
    ) -> Self {
        // The internal memory counts in bytes.
        iv.add_counter(byte_addr / AES_BLOCK_SZ);
        Self { engine, iv, addr, sectors, direction }
    }
}

const fn timing(timing: NdmaTiming) -> u32 {
    ndma_timing(timing as u32) | ndma_tx_mode(NdmaTxMode::Timing as u32)
}

impl AesTransfer {
    pub const FIFO: Fifo = Fifo::Bits32;

    pub fn start(&mut self) {
        self.engine.select_key_slot(AesKeySlot::Nand);
        self.engine.set_iv(self.iv);
        REG_AES_LEN.write((self.sectors * (BLK_SECTOR_SZ / AES_BLOCK_SZ)) << 16);

        let card = (SDMC.fifo_addr(), NdmaMode::Fixed);
        let aes_in = (REG_AES_WRFIFO.addr(), NdmaMode::Fixed);
        let aes_out = (REG_AES_RDFIFO.addr(), NdmaMode::Fixed);
        let memory = (self.addr, NdmaMode::Increment);
        let words = self.sectors * BLK_SECTOR_SZ_WORDS;
        const PIECE: u32 = AES_FIFO_SZ_WORDS;
        let by_hand = ndma_tx_mode(NdmaTxMode::Immediate as u32);
        // SAFETY: `new` requires a valid buffer, and the other ends are FIFOs.
        #[allow(unsafe_code)]
        unsafe {
            match self.direction {
                Direction::Read => {
                    setup_dma(CARD_DMA, card, aes_in, PIECE, PIECE, by_hand);
                    let flags = timing(NdmaTiming::AesRdFifo);
                    setup_dma(MEMORY_DMA, aes_out, memory, PIECE, words, flags);
                }
                Direction::Write => {
                    setup_dma(CARD_DMA, aes_out, card, PIECE, PIECE, by_hand);
                    let flags = timing(NdmaTiming::AesWrFifo);
                    setup_dma(MEMORY_DMA, memory, aes_in, PIECE, words, flags);
                }
            }
            ndma::control(MEMORY_DMA).modify(|v| v | NDMA_START);
        }
        REG_AES_CNT.write(
            AES_WRFIFO_FLUSH
                | AES_RDFIFO_FLUSH
                | aes_wrfifo_dma_size(AesWrfifoDmaSize::A16 as u32)
                | aes_rdfifo_dma_size(AesRdfifoDmaSize::A16 as u32)
                | aes_mode(AesMode::Ctr as u32)
                | AES_ENABLE,
        );
    }

    pub fn block(&mut self) {
        for _ in 0..BLK_SECTOR_SZ / AES_FIFO_SZ {
            match self.direction {
                Direction::Read => aes::wait_write_fifo(),
                Direction::Write => aes::wait_read_fifo(),
            }
            // SAFETY: moves one piece between two FIFOs.
            #[allow(unsafe_code)]
            unsafe {
                ndma::control(CARD_DMA).modify(|v| v | NDMA_START)
            };
            ndma::busy_wait(CARD_DMA);
        }
    }

    pub fn finish(&mut self, ok: bool) {
        if ok {
            ndma::busy_wait(MEMORY_DMA);
        } else {
            // SAFETY: only stops the transfers.
            #[allow(unsafe_code)]
            unsafe {
                ndma::control(CARD_DMA).write(0);
                ndma::control(MEMORY_DMA).write(0);
            }
            REG_AES_CNT.write(AES_WRFIFO_FLUSH | AES_RDFIFO_FLUSH);
        }
    }
}
