// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! File system inside of the ROM image of the program.

use crate::{
    blk::{self, BlkDevice},
    gbacart, ntrcard,
    sync::Mutex,
};
use calico_abi::{
    env::{EnvBootSrc, NdsHeader},
    mm::{MM_CARTROM, MM_CARTROM_SZ},
    mm_env::MM_ENV_TWL_DEVICE_LIST,
};
use calico_dev::fat::{self, FatFile, FatVolume};
use calico_hw::{
    cell::IrqCell,
    mem::{APP_NDS_HEADER, ARGV_HEADER, BOOT_PARAM, Shared},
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

/// Reads the cartridge in the slot of the GBA. [`gbacart::open`] has to come first.
#[derive(Clone, Copy, Debug)]
pub struct GbaCartReader;

impl RomReader for GbaCartReader {
    fn read(&self, offset: u32, out: &mut [u8]) -> Result<(), Error> {
        let is_inside = offset <= MM_CARTROM_SZ && out.len() <= (MM_CARTROM_SZ - offset) as usize;
        if !is_inside || !gbacart::is_open() {
            return Err(Error::Read);
        }
        for (addr, byte) in (MM_CARTROM + offset..).zip(out) {
            // SAFETY: the range is inside of the memory of the slot, which this processor owns. It
            // holds no Rust objects, and any bits are a valid byte.
            #[allow(unsafe_code)]
            {
                *byte = unsafe { Shared::<u8>::at(addr) }.read();
            }
        }
        Ok(())
    }
}

/// Whether the cartridge in the slot of the GBA has the file system of this program.
fn is_on_gba_cart(params: &NitroRomParams) -> bool {
    let mut tables = [0; 16];
    let place = core::mem::offset_of!(NdsHeader, fnt_rom_offset) as u32;
    let own = [params.fnt_offset, params.fnt_sz, params.fat_offset, params.fat_sz];
    GbaCartReader.read(place, &mut tables).is_ok()
        && tables.as_chunks().0.iter().map(|field| u32::from_le_bytes(*field)).eq(own)
}

struct Storage(BlkDevice);

impl fat::Disc for Storage {
    fn read_sectors(&self, first: u32, out: &mut [u8]) -> Result<(), fat::Error> {
        blk::read_sectors(self.0, first, out).map_err(|_| fat::Error::Read)
    }
}

struct ProgramFile {
    path: [u8; 1024],
    volume: FatVolume<Storage>,
    file: Option<FatFile>,
}

static FILE: Mutex<ProgramFile> = Mutex::new(ProgramFile {
    path: [0; _],
    volume: FatVolume::new(Storage(BlkDevice::Dldi)),
    file: None,
});

impl ProgramFile {
    /// Opens the file that the first argument names, for example `fat:/games/program.nds`.
    fn open(&mut self) -> Result<(), fat::Error> {
        self.file = None;
        let path = program_path(&mut self.path).ok_or(fat::Error::NotFound)?;
        let (device, path) = path.split_once(':').ok_or(fat::Error::NotFound)?;
        // Other partitions than the first have their number at the end.
        let name = device.trim_end_matches(|c: char| c.is_ascii_digit());
        let partition = match &device[name.len()..] {
            "" => None,
            number => {
                Some(number.parse::<usize>().map_err(|_| fat::Error::NotFound)?.wrapping_sub(1))
            }
        };
        let device = match name {
            "fat" => BlkDevice::Dldi,
            "sd" => BlkDevice::TwlSdCard,
            "nand" => BlkDevice::TwlNandAes,
            _ => return Err(fat::Error::NotFound),
        };
        blk::init();
        blk::init_device(device).map_err(|_| fat::Error::Read)?;
        self.volume.disc = Storage(device);
        self.volume.mount(partition)?;
        self.file = Some(self.volume.find(path)?);
        Ok(())
    }
}

/// Copies the first argument of the program into `buffer`.
///
/// Loaders on flash cards pass the path of the program there, for example `fat:/games/program.nds`.
/// The result is `None` without an argument, or if it is longer than `buffer` or no text.
pub fn program_path(buffer: &mut [u8]) -> Option<&str> {
    if shared_field!(ARGV_HEADER, argc).read() <= 0 {
        return None;
    }
    // The startup code of the ARM7 puts the arguments into this part of main RAM.
    let read = |addr: u32| {
        let is_shared = (MM_ENV_TWL_DEVICE_LIST..0x300_0000).contains(&addr);
        // SAFETY: this memory holds nothing but values that both processors share, and any bits are
        // a valid byte.
        #[allow(unsafe_code)]
        is_shared.then(|| unsafe { Shared::<u8>::at(addr) }.read())
    };
    let argv = shared_field!(ARGV_HEADER, argv).read();
    let mut addr = [0; 4];
    for (i, byte) in (0..).zip(&mut addr) {
        *byte = read(argv.wrapping_add(i))?;
    }
    let addr = u32::from_le_bytes(addr);
    for (i, out) in buffer.iter_mut().enumerate() {
        *out = read(addr.wrapping_add(i as u32))?;
        if *out == 0 {
            return core::str::from_utf8(&buffer[..i]).ok();
        }
    }
    None
}

/// Reads the file that is open in [`FILE`].
struct SelfFile;

impl RomReader for SelfFile {
    fn read(&self, offset: u32, out: &mut [u8]) -> Result<(), Error> {
        let ProgramFile { volume, file, .. } = &mut *FILE.lock();
        let file = file.as_mut().ok_or(Error::Read)?;
        volume.read(file, offset, out).map_err(|_| Error::Read)
    }
}

/// Makes [`open_self`] read the ROM image of the program in another way.
///
/// This is for programs that come from somewhere else than a game card or a FAT volume.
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
/// Without a reader from [`set_self_reader`], the first argument of the program decides where that
/// is:
///
/// - Loaders on flash cards, and some emulators, pass the path of the ROM image. This reads the
///   file from the FAT volume that the path names: `fat:` for the flash card, `sd:` for the SD card
///   of the DSi, or `nand:` for its internal memory. The ARM7 has to call [`blk::init`].
/// - Without an argument, this reads the cartridge in the slot of the GBA if the program is on it.
/// - Otherwise it reads the game card if the program started from it. That is the case in other
///   emulators.
#[doc(alias = "nitroromGetSelf")]
pub fn open_self() -> Result<NitroRom<SelfReader>, Error> {
    let params = self_params();
    if let Some(reader) = READER.with(|r| *r) {
        return NitroRom::open(reader, &params);
    }
    if shared_field!(ARGV_HEADER, argc).read() > 0 {
        FILE.lock().open().map_err(|error| match error {
            fat::Error::NotFound => Error::NotFound,
            _ => Error::Read,
        })?;
        let rom = NitroRom::open(&SelfFile as SelfReader, &params)?;
        set_self_reader(&SelfFile);
        return Ok(rom);
    }
    let was_open = gbacart::is_open();
    if gbacart::open().is_ok() {
        if is_on_gba_cart(&params) {
            let rom = NitroRom::open(&GbaCartReader as SelfReader, &params)?;
            set_self_reader(&GbaCartReader);
            return Ok(rom);
        }
        if !was_open {
            gbacart::close();
        }
    }
    let from_card =
        u32::from(shared_field!(BOOT_PARAM, boot_src).read()) == EnvBootSrc::Card as u32;
    if !from_card {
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
