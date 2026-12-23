// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! File system inside of the ROM image of the program.

use crate::{ntrcard, sync::Mutex};
use calico_abi::env::EnvBootSrc;
use calico_hw::{
    cell::IrqCell,
    mem::{APP_NDS_HEADER, ARGV_HEADER, BOOT_PARAM},
    shared_field,
};

pub use calico_abi::nitrorom::*;

/// Reads the game card in the slot. [`ntrcard::open`] has to come first.
#[derive(Clone, Copy, Debug)]
pub struct CardReader {
    /// DMA channel for the transfers, or `None` to let the processor do them.
    pub dma: Option<usize>,
}

impl RomReader for CardReader {
    fn read(&self, offset: u32, out: &mut [u8]) -> Result<(), Error> {
        ntrcard::read(self.dma, offset, out).map_err(|_| Error::Read)
    }
}

type SelfReader = &'static (dyn RomReader + Sync);

static READER: IrqCell<Option<SelfReader>> = IrqCell::new(None);
static CARD: Mutex<CardReader> = Mutex::new(CardReader { dma: None });

/// Reads the card with the channel in [`CARD`].
struct SelfCard;

impl RomReader for SelfCard {
    fn read(&self, offset: u32, out: &mut [u8]) -> Result<(), Error> {
        let reader = *CARD.lock();
        reader.read(offset, out)
    }
}

/// Sets how [`open_self`] reads the ROM image of the program.
///
/// Programs that run from a file need this: open the file that the first argument names, and pass
/// a reader for it.
pub fn set_self_reader(reader: SelfReader) {
    READER.with(|r| *r = Some(reader));
}

/// Sets the DMA channel that [`open_self`] uses for game cards.
#[doc(alias = "g_nitroromCardDmaChannel")]
pub fn set_card_dma(dma: Option<usize>) {
    CARD.lock().dma = dma;
}

/// Where the file system of the program is in its ROM image.
pub fn self_params() -> NitroRomParams {
    NitroRomParams {
        fat_offset: shared_field!(APP_NDS_HEADER, fat_rom_offset).read(),
        fat_sz: shared_field!(APP_NDS_HEADER, fat_size).read(),
        fnt_offset: shared_field!(APP_NDS_HEADER, fnt_rom_offset).read(),
        fnt_sz: shared_field!(APP_NDS_HEADER, fnt_size).read(),
        img_offset: 0,
    }
}

/// Opens the file system of the program.
///
/// This uses the reader of [`set_self_reader`]. Without one, it reads the game card if the program
/// started from it and got no arguments, which is the case in emulators.
#[doc(alias = "nitroromGetSelf")]
pub fn open_self() -> Result<NitroRom<SelfReader>, Error> {
    let params = self_params();
    if let Some(reader) = READER.with(|r| *r) {
        return NitroRom::open(reader, &params);
    }
    let from_card =
        u32::from(shared_field!(BOOT_PARAM, boot_src).read()) == EnvBootSrc::Card as u32;
    if shared_field!(ARGV_HEADER, argc).read() > 0 || !from_card {
        return Err(Error::Read);
    }
    let was_open = ntrcard::is_open();
    ntrcard::open().map_err(|_| Error::Read)?;
    let result = NitroRom::open(&SelfCard as SelfReader, &params);
    match result {
        Ok(_) => set_self_reader(&SelfCard),
        Err(_) if !was_open => ntrcard::close(),
        Err(_) => {}
    }
    result
}
