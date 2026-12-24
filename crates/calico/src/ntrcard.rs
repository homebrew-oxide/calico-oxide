// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! DS cards in the main cartridge slot.
//!
//! Only one processor at a time can use the slot. A card starts in
//! [`Init`](NtrCardMode::Init) mode, and goes through [`Secure`](NtrCardMode::Secure) to
//! [`Main`](NtrCardMode::Main) mode, which is where games find it.
//!
//! Functions with a `dma` argument use that DMA channel, or the processor for `None`.

use crate::{scfg, sync::Mutex, thread};
use calico_abi::{
    dma::*,
    env::EnvBootSrc,
    irq::IRQ_SLOT1_TX,
    scfg::{SCFG_MC_IS_EJECTED, SCFG_MC_POWER_MASK, SCFG_MC_POWER_ON},
    system::EXMEMCNT_NDS_SLOT_ARM7,
};
use calico_hw::{
    dma::{self, DmaTiming},
    irq,
    mem::{APP_NDS_HEADER, BOOT_PARAM, CacheAligned, Shared, TRANSFER},
    regs::*,
    shared_field,
};

pub use calico_abi::ntrcard::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// The other processor uses the slot.
    InUse,
    /// [`open`] has to come first.
    NotOpen,
    /// The card is in a mode where this is not possible.
    WrongMode,
    /// There is no card, or the slot has no power.
    NoCard,
    /// The buffer is not aligned as the transfer needs it, or in memory that DMA cannot reach.
    Unreachable,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::InUse => "the other processor uses the card slot",
            Self::NotOpen => "the card is not open",
            Self::WrongMode => "not possible in this mode of the card",
            Self::NoCard => "no card, or the slot has no power",
            Self::Unreachable => "the buffer is not aligned, or out of reach of DMA",
        })
    }
}

impl core::error::Error for Error {}

const SECTOR_WORDS: usize = NTRCARD_SECTOR_SZ as usize / 4;

struct Card {
    mode: NtrCardMode,
    romcnt: u32,
    /// ROM offset of `cache`.
    cached: Option<u32>,
    cache: CacheAligned<[u32; SECTOR_WORDS]>,
    secure: NtrCardSecure,
    opened_before: bool,
}

static CARD: Mutex<Card> = Mutex::new(Card {
    mode: NtrCardMode::None,
    romcnt: 0,
    cached: None,
    cache: CacheAligned([0; _]),
    secure: NtrCardSecure {
        romcnt: 0,
        fixed_arg: 0,
        counter: 0,
        delay: 0,
        is_1trom: false,
        is_twl: false,
    },
    opened_before: false,
});

const ARM7_BIT: u16 = EXMEMCNT_NDS_SLOT_ARM7 as u16;

/// The ARM7 cannot change the register, so it publishes its claims here.
fn arm7_claims() -> Shared<u16> {
    shared_field!(TRANSFER, exmemcnt_mirror)
}

fn is_owned_by_arm9() -> bool {
    REG_EXMEMCNT.read() & ARM7_BIT == 0
}

fn is_owned_by_arm7() -> bool {
    arm7_claims().read() & ARM7_BIT != 0
}

/// Whether this processor owns the slot.
pub fn is_open() -> bool {
    if cfg!(target_feature = "v5te") { is_owned_by_arm9() } else { is_owned_by_arm7() }
}

fn is_card_present() -> bool {
    let mask = SCFG_MC_POWER_MASK | SCFG_MC_IS_EJECTED;
    // The DS cannot tell, so there is a card.
    !scfg::is_present() || u32::from(REG_SCFG_MC.read()) & mask == SCFG_MC_POWER_ON
}

/// Claims the slot for this processor.
///
/// The first call guesses the state of the card: a card that the program started from is in main
/// mode, any other one is in no known mode. This fails while the ARM7 uses a DLDI driver for the
/// slot.
#[doc(alias = "ntrcardOpen")]
pub fn open() -> Result<(), Error> {
    let mut card = CARD.lock();
    if is_open() {
        return Ok(());
    }
    #[cfg(target_feature = "v5te")]
    {
        if is_owned_by_arm7() {
            return Err(Error::InUse);
        }
        REG_EXMEMCNT.modify(|v| v & !ARM7_BIT);
    }
    #[cfg(not(target_feature = "v5te"))]
    {
        if is_owned_by_arm9() {
            return Err(Error::InUse);
        }
        arm7_claims().write(arm7_claims().read() | ARM7_BIT);
    }
    irq::enable(IRQ_SLOT1_TX);
    card.cached = None;
    if !card.opened_before {
        card.opened_before = true;
        let boot_src = shared_field!(BOOT_PARAM, boot_src).read();
        if u32::from(boot_src) == EnvBootSrc::Card as u32 {
            card.mode = NtrCardMode::Main;
            let normal = shared_field!(APP_NDS_HEADER, cardcnt_normal).read();
            card.romcnt = normal & !ntrcard_romcnt_blk_size(7)
                | NTRCARD_ROMCNT_START
                | NTRCARD_ROMCNT_NO_RESET;
        }
    }
    Ok(())
}

/// Releases the slot.
#[doc(alias = "ntrcardClose")]
pub fn close() {
    let _card = CARD.lock();
    if !is_open() {
        return;
    }
    irq::disable(IRQ_SLOT1_TX);
    REG_NTRCARD_CNT.write(0);
    #[cfg(target_feature = "v5te")]
    REG_EXMEMCNT.modify(|v| v | ARM7_BIT);
    #[cfg(not(target_feature = "v5te"))]
    arm7_claims().write(arm7_claims().read() & !ARM7_BIT);
}

fn wait_idle() {
    while REG_NTRCARD_ROMCNT.read() & NTRCARD_ROMCNT_BUSY != 0 {
        thread::wait_irq(false, IRQ_SLOT1_TX);
    }
}

fn set_command([high, low]: [u32; 2]) {
    while REG_NTRCARD_ROMCNT.read() & NTRCARD_ROMCNT_BUSY != 0 {}
    let cnt = NTRCARD_CNT_MODE_ROM | NTRCARD_CNT_TX_IE | NTRCARD_CNT_ENABLE;
    REG_NTRCARD_CNT.write(cnt as u16);
    REG_NTRCARD_ROMCMD_HI.write(high.swap_bytes());
    REG_NTRCARD_ROMCMD_LO.write(low.swap_bytes());
}

fn receive_by_cpu(romcnt: u32, mut store: impl FnMut(u32)) {
    REG_NTRCARD_ROMCNT.write(romcnt);
    loop {
        let status = REG_NTRCARD_ROMCNT.read();
        if status & NTRCARD_ROMCNT_DATA_READY != 0 {
            store(REG_NTRCARD_FIFO.read());
        }
        if status & NTRCARD_ROMCNT_BUSY == 0 {
            break;
        }
    }
}

/// Lets the card feed one word at a time to a DMA channel.
///
/// # Safety
///
/// The channel writes as many words to `dst` as the block size in `romcnt` says, always to the same
/// word if `dst_mode` is `Fixed`.
#[allow(unsafe_code)]
unsafe fn receive_by_dma(romcnt: u32, channel: usize, dst: u32, dst_mode: DmaMode) {
    dma::busy_wait(channel);
    let flags = dma_mode_dst(dst_mode as u32)
        | dma_mode_src(DmaMode::Fixed as u32)
        | DMA_MODE_REPEAT
        | DMA_UNIT_32
        | dma::timing(DmaTiming::Slot1)
        | DMA_START;
    // SAFETY: the caller provides the destination, and this waits until the transfer is over.
    unsafe { dma::start(channel, dst, REG_NTRCARD_FIFO.addr(), 1, flags) };
    REG_NTRCARD_ROMCNT.write(romcnt);
    wait_idle();
    // SAFETY: this ends the transfer.
    unsafe { dma::control_flags(channel) }.write(0);
}

/// Whether a transfer to the buffer can work.
fn check_buffer(dma: Option<usize>, buffer: &[u32]) -> Result<(), Error> {
    #[cfg(target_feature = "v5te")]
    if dma.is_some() {
        use calico_abi::mm::{arm9::*, *};
        let addr = buffer.as_ptr() as usize as u32;
        let is_tcm = addr < MM_MAINRAM || (MM_DTCM..MM_TWLWRAM_MAP).contains(&addr);
        if is_tcm || !addr.is_multiple_of(32) || !size_of_val(buffer).is_multiple_of(32) {
            return Err(Error::Unreachable);
        }
    }
    let _ = (dma, buffer);
    Ok(())
}

/// Receives as many words as the buffer has, which has to match the block size in `romcnt`.
#[allow(unsafe_code)]
fn receive(romcnt: u32, dma: Option<usize>, buffer: &mut [u32]) {
    let Some(channel) = dma else {
        let mut words = buffer.iter_mut();
        return receive_by_cpu(romcnt, |word| {
            if let Some(slot) = words.next() {
                *slot = word;
            }
        });
    };
    // SAFETY: the buffer is borrowed until the end of the transfer and has the right size.
    // `check_buffer` made sure that it has its cache lines to itself.
    unsafe {
        #[cfg(target_feature = "v5te")]
        calico_hw::cache::dcache_invalidate(buffer.as_ptr().cast(), size_of_val(buffer));
        let dst = buffer.as_mut_ptr() as usize as u32;
        receive_by_dma(romcnt, channel, dst, DmaMode::Increment);
    }
}

impl Card {
    fn require(&self, modes: &[NtrCardMode]) -> Result<(), Error> {
        if !is_open() {
            Err(Error::NotOpen)
        } else if !modes.contains(&self.mode) {
            Err(Error::WrongMode)
        } else {
            Ok(())
        }
    }

    fn require_readable(&self) -> Result<(), Error> {
        self.require(&[NtrCardMode::Init, NtrCardMode::Main])
    }

    fn pick(&self, init: NtrCardCmd, main: NtrCardCmd) -> u32 {
        (if self.mode == NtrCardMode::Main { main } else { init }) as u32
    }

    /// Starts a sector read and returns the value that `receive` needs.
    fn begin_sector(&self, offset: u32) -> u32 {
        let command = self.pick(NtrCardCmd::InitRomRead, NtrCardCmd::MainRomRead);
        set_command([command << 24 | offset >> 8, offset << 24]);
        self.romcnt | ntrcard_romcnt_blk_size(NtrCardBlkSize::Sector as u32)
    }

    fn load_cache(&mut self, dma: Option<usize>, offset: u32) {
        if self.cached != Some(offset) {
            let romcnt = self.begin_sector(offset);
            receive(romcnt, dma, &mut self.cache.0);
            self.cached = Some(offset);
        }
    }
}

#[doc(alias = "ntrcardGetMode")]
pub fn mode() -> NtrCardMode {
    CARD.lock().mode
}

/// Forgets the state of the card, for example after it lost power.
#[doc(alias = "ntrcardClearState")]
pub fn clear_state() {
    let mut card = CARD.lock();
    card.mode = NtrCardMode::None;
    card.romcnt = 0;
    card.cached = None;
}

/// Sets the timing of the card, as the bits of [`NTRCARD_PARAM_MASK`]. Without a known mode, nothing
/// happens.
#[doc(alias = "ntrcardSetParams")]
pub fn set_params(params: u32) {
    let mut card = CARD.lock();
    if card.mode != NtrCardMode::None {
        card.romcnt = card.romcnt & !NTRCARD_PARAM_MASK | params & NTRCARD_PARAM_MASK;
    }
}

/// Takes the card out of its reset and brings it from no mode to [`Init`](NtrCardMode::Init) mode.
#[allow(unsafe_code)]
#[doc(alias = "ntrcardStartup")]
pub fn start_up(dma: Option<usize>) -> Result<(), Error> {
    let mut card = CARD.lock();
    card.require(&[NtrCardMode::None])?;
    if !is_card_present() {
        return Err(Error::NoCard);
    }
    // These are the slowest timings.
    card.mode = NtrCardMode::Init;
    card.romcnt = NTRCARD_ROMCNT_START | NTRCARD_ROMCNT_NO_RESET | NTRCARD_PARAM_MASK;
    REG_NTRCARD_ROMCNT.write(card.romcnt & !NTRCARD_ROMCNT_START);
    thread::sleep_us(120_000);

    set_command([(NtrCardCmd::Init as u32) << 24, 0]);
    let romcnt = NTRCARD_ROMCNT_START
        | NTRCARD_ROMCNT_NO_RESET
        | NTRCARD_ROMCNT_CLK_DIV_8
        | ntrcard_romcnt_blk_size(NtrCardBlkSize::Bytes0x2000 as u32)
        | ntrcard_romcnt_gap2_len(0x18);
    // The card answers with data that has no meaning.
    match dma {
        // SAFETY: the word is reserved for this channel.
        Some(channel) => unsafe {
            let unused = dma::fill_value(channel) as usize as u32;
            receive_by_dma(romcnt, channel, unused, DmaMode::Fixed);
        },
        None => receive_by_cpu(romcnt, |_| {}),
    }
    Ok(())
}

/// Reads the identification of a card in [`Init`](NtrCardMode::Init) or
/// [`Main`](NtrCardMode::Main) mode.
#[doc(alias = "ntrcardGetChipId")]
pub fn chip_id() -> Result<NtrChipId, Error> {
    let card = CARD.lock();
    card.require_readable()?;
    let command = card.pick(NtrCardCmd::InitGetChipId, NtrCardCmd::MainGetChipId);
    set_command([command << 24, 0]);
    let mut id = [0];
    let romcnt = card.romcnt | ntrcard_romcnt_blk_size(NtrCardBlkSize::Bytes4 as u32);
    receive(romcnt, None, &mut id);
    Ok(NtrChipId(id[0]))
}

/// Reads a sector of the ROM in [`Init`](NtrCardMode::Init) or [`Main`](NtrCardMode::Main) mode.
///
/// Cards only show part of the ROM, depending on the mode. DMA on the ARM9 needs a buffer that is
/// aligned to 32 bytes and not in TCM.
#[doc(alias = "ntrcardRomReadSector")]
pub fn read_sector(
    dma: Option<usize>,
    offset: u32,
    buffer: &mut [u32; SECTOR_WORDS],
) -> Result<(), Error> {
    check_buffer(dma, buffer)?;
    let card = CARD.lock();
    card.require_readable()?;
    receive(card.begin_sector(offset), dma, buffer);
    Ok(())
}

/// Reads any part of the ROM into any buffer. Whole sectors in a buffer that [`read_sector`] can
/// use are the fastest.
#[allow(unsafe_code)]
#[doc(alias = "ntrcardRomRead")]
pub fn read(dma: Option<usize>, offset: u32, buffer: &mut [u8]) -> Result<(), Error> {
    let mut card = CARD.lock();
    card.require_readable()?;
    let mut offset = offset;
    let mut rest = buffer;
    while !rest.is_empty() {
        let part = ntrcard_first_part(offset, rest.len());
        let (chunk, tail) = rest.split_at_mut(part.len);
        // SAFETY: every bit pattern is valid for both types.
        let (_, words, _) = unsafe { chunk.align_to_mut::<u32>() };
        if words.len() == SECTOR_WORDS
            && card.cached != Some(part.sector)
            && check_buffer(dma, words).is_ok()
        {
            receive(card.begin_sector(part.sector), dma, words);
        } else {
            card.load_cache(dma, part.sector);
            for (i, byte) in chunk.iter_mut().enumerate() {
                let at = part.start + i;
                *byte = card.cache.0[at / 4].to_le_bytes()[at % 4];
            }
        }
        offset += part.len as u32;
        rest = tail;
    }
    Ok(())
}

/// Brings the card from [`Init`](NtrCardMode::Init) to [`Secure`](NtrCardMode::Secure) mode.
#[doc(alias = "ntrcardEnterSecure")]
pub fn enter_secure(secure: NtrCardSecure) -> Result<(), Error> {
    let mut card = CARD.lock();
    card.require(&[NtrCardMode::Init])?;
    set_command(secure.enter_command());
    REG_NTRCARD_ROMCNT.write(card.romcnt);
    wait_idle();
    card.mode = NtrCardMode::Secure;
    card.secure = secure;
    card.secure.romcnt &= NTRCARD_PARAM_MASK;
    Ok(())
}

/// The state of secure mode, with the counter for the next command.
pub fn secure_state() -> Option<NtrCardSecure> {
    let card = CARD.lock();
    (card.mode == NtrCardMode::Secure).then_some(card.secure)
}

/// Sends an encrypted command and receives a block. The buffer has to have the size of the block.
///
/// # Panics
///
/// Panics if the buffer has another size.
#[doc(alias = "ntrcardSecureCmd")]
pub fn secure_command(
    dma: Option<usize>,
    command: [u32; 2],
    size: NtrCardBlkSize,
    buffer: &mut [u32],
) -> Result<(), Error> {
    assert_eq!(size_of_val(buffer), size.bytes());
    check_buffer(dma, buffer)?;
    let mut card = CARD.lock();
    card.require(&[NtrCardMode::Secure])?;
    let secure = card.secure;
    set_command([command[1], command[0]]);
    let mut romcnt = secure.control();
    if size.bytes() <= 4 {
        romcnt = ntrcard_merge_gaps(romcnt);
    }
    if secure.is_1trom {
        // The card needs the command twice, and time to decrypt it in between.
        REG_NTRCARD_ROMCNT.write(romcnt);
        thread::sleep_ticks(u32::from(secure.delay) * (256 / 64));
        wait_idle();
    }
    if buffer.is_empty() {
        REG_NTRCARD_ROMCNT.write(romcnt);
        wait_idle();
    } else {
        // One-transistor cards send every sector as a block of its own.
        let block = if secure.is_1trom && size.bytes() > 4 { NtrCardBlkSize::Sector } else { size };
        for chunk in buffer.chunks_mut(block.bytes() / 4) {
            receive(romcnt | ntrcard_romcnt_blk_size(block as u32), dma, chunk);
        }
    }
    card.secure.counter = card.secure.counter.wrapping_add(1);
    Ok(())
}

/// Starts the encryption of the data with two 39-bit seeds, in secure mode.
#[doc(alias = "ntrcardSetPngSeed")]
pub fn set_png_seed(seed0: u64, seed1: u64) -> Result<(), Error> {
    let mut card = CARD.lock();
    card.require(&[NtrCardMode::Secure])?;
    REG_NTRCARD_SEED0_LO.write(seed0 as u32);
    REG_NTRCARD_SEED1_LO.write(seed1 as u32);
    REG_NTRCARD_SEED0_HI.write((seed0 >> 32) as u16 & 0x7f);
    REG_NTRCARD_SEED1_HI.write((seed1 >> 32) as u16 & 0x7f);
    let encrypt = NTRCARD_ROMCNT_ENCR_DATA | NTRCARD_ROMCNT_ENCR_ENABLE;
    REG_NTRCARD_ROMCNT.write(encrypt | NTRCARD_ROMCNT_SEED_APPLY | NTRCARD_ROMCNT_NO_RESET);
    card.secure.romcnt |= encrypt;
    Ok(())
}

/// Notes that the card went from [`Secure`](NtrCardMode::Secure) to [`Main`](NtrCardMode::Main)
/// mode, after the command for that.
#[doc(alias = "ntrcardLeaveSecure")]
pub fn leave_secure() -> Result<(), Error> {
    let mut card = CARD.lock();
    card.require(&[NtrCardMode::Secure])?;
    card.mode = NtrCardMode::Main;
    card.romcnt |= NTRCARD_ROMCNT_ENCR_DATA | NTRCARD_ROMCNT_ENCR_ENABLE | NTRCARD_ROMCNT_ENCR_CMD;
    card.cached = None;
    Ok(())
}
