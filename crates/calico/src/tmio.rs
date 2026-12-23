// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! SD host controllers of the DSi. [`SDMC`] drives the SD card and the internal memory, [`SDIO`]
//! the wireless hardware.

use crate::{
    sync::Mutex,
    thread::{self, WaitQueue},
};
use calico_abi::{irq::arm7::*, ndma::*};
use calico_dev::tmio::*;
use calico_hw::{
    cell::IrqCell,
    cpu::{IrqGuard, compiler_barrier},
    irq, ndma,
    regs::{Reg, tmio, tmio_fifo, tmio32},
};
use calico_sched::Match;
use core::{mem::transmute, ptr::NonNull};

pub use calico_dev::tmio::{Data, Error, Host, Port, Response, decode_tran_speed, select_clock};

const TX_BITS: u32 = TMIO_STAT_CMD_RESPEND | TMIO_STAT_CMD_DATAEND | ERROR_BITS;
const INSREM_BITS: u16 = (TMIO_STAT_PORT0_REMOVE | TMIO_STAT_PORT0_INSERT) as u16;
const FIFO16_RECV: u16 = (TMIO_STAT_FIFO16_RECV >> 16) as u16;
const FIFO16_SEND: u16 = (TMIO_STAT_FIFO16_SEND >> 16) as u16;

/// Moves the data of a command between the FIFO and memory.
pub(crate) trait Transfer: Send {
    /// Runs before the command is sent.
    fn start(&mut self) {}

    /// Moves one block, in interrupt mode. Not used when [`Self::fifo`] is `None`.
    fn block(&mut self) {}

    /// The FIFO that [`Self::block`] uses.
    fn fifo(&self) -> Option<Fifo>;

    /// Runs after the command, which may have failed. Returns the errors of the data.
    fn finish(&mut self, ok: bool) -> u32;
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fifo {
    Bits16,
    Bits32,
}

struct Active {
    cmd: u32,
    errors: u32,
    response: Response,
    responded: bool,
    pending_blocks: u16,
    transfer: Option<NonNull<dyn Transfer>>,
}

// SAFETY: transfers are `Send`, and only the interrupt handler uses the pointer.
#[allow(unsafe_code)]
unsafe impl Send for Active {}

impl Active {
    fn is_done(&self) -> bool {
        self.errors != 0 || self.responded && self.pending_blocks == 0
    }
}

struct State {
    active: Option<Active>,
    /// The interrupt of the card waits for its acknowledgement.
    card_irq_deferred: bool,
    /// The acknowledgement waits for the end of the command.
    card_ack_deferred: bool,
    on_card_irq: Option<fn()>,
    on_insert: Option<fn(bool)>,
}

/// SD host controller.
#[doc(alias = "TmioCtl")]
pub struct Tmio {
    index: usize,
    dma_channel: usize,
    dma_timing: ndma::NdmaTiming,
    /// The settings that the controller has now. Also serializes commands.
    port: Mutex<Option<Port>>,
    state: IrqCell<State>,
    done: WaitQueue,
}

/// Controller of the SD card slot (port 0) and the internal memory (port 1).
pub static SDMC: Tmio = Tmio::new(0, 3, ndma::NdmaTiming::Tmio0);

/// Controller of the wireless hardware.
pub static SDIO: Tmio = Tmio::new(1, 1, ndma::NdmaTiming::Tmio1);

impl Tmio {
    const fn new(index: usize, dma_channel: usize, dma_timing: ndma::NdmaTiming) -> Self {
        Self {
            index,
            dma_channel,
            dma_timing,
            port: Mutex::new(None),
            state: IrqCell::new(State {
                active: None,
                card_irq_deferred: false,
                card_ack_deferred: false,
                on_card_irq: None,
                on_insert: None,
            }),
            done: WaitQueue::new(),
        }
    }

    fn reg(&self, offset: u32) -> Reg<u16> {
        tmio(self.index, offset)
    }

    /// Writes a 32-bit register the way the hardware needs it.
    fn write32(&self, offset: u32, value: u32) {
        self.reg(offset).write(value as u16);
        self.reg(offset + 2).write((value >> 16) as u16);
    }

    fn modify32(&self, offset: u32, f: impl FnOnce(u32) -> u32) {
        self.write32(offset, f(tmio32(self.index, offset).read()));
    }

    fn status(&self) -> u32 {
        tmio32(self.index, TMIO_STAT).read()
    }

    /// Resets the controller and starts to serve its interrupts. Returns `false` if the program
    /// has no access to it.
    #[doc(alias = "tmioInit")]
    pub fn init(&self) -> bool {
        let mut port = self.port.lock();
        if tmio_portsel_numports(self.reg(TMIO_PORTSEL).read().into()) == 0 {
            return false;
        }
        *port = None;

        self.reg(TMIO_RESET).modify(|v| v & !1);
        self.reg(TMIO_RESET).modify(|v| v | 1);

        self.write32(TMIO_MASK, !0);
        self.reg(TMIO_SDIOCTL).write(0);
        self.reg(TMIO_SDIO_MASK).write(!0);
        // The same for the ports from 1 on.
        self.reg(TMIO_EXT_SDIO).write(7 << 8);
        self.write32(TMIO_EXT_MASK, !0);

        self.reg(TMIO_CNT32).write((TMIO_CNT32_ENABLE | TMIO_CNT32_FIFO_CLEAR) as u16);
        self.reg(TMIO_FIFOCTL).write(TMIO_FIFOCTL_MODE32 as u16);
        let option = tmio_option_detect(14) | tmio_option_timeout(14) | TMIO_OPTION_NO_C2;
        self.reg(TMIO_OPTION).write(option as u16);

        let (mask, handler): (_, fn()) = match self.index {
            0 => (IRQ2_TMIO0, || SDMC.irq()),
            _ => (IRQ2_TMIO1, || SDIO.irq()),
        };
        irq::second::set(mask, handler);
        irq::second::enable(mask);
        true
    }

    fn enable_card_irq(&self, enable: bool) {
        if enable {
            self.reg(TMIO_SDIO_MASK).modify(|v| v & !1);
            self.reg(TMIO_SDIOCTL).modify(|v| v | 1);
        } else {
            self.reg(TMIO_SDIO_MASK).modify(|v| v | 1);
            self.reg(TMIO_SDIOCTL).modify(|v| v & !1);
        }
    }

    /// Sets the function that runs in interrupt mode when a card is inserted (`true`) or removed.
    #[doc(alias("tmioSetPortInsRemHandler", "TmioInsRemHandler"))]
    pub fn set_insert_handler(&self, handler: Option<fn(bool)>) {
        self.state.with(|s| {
            s.on_insert = handler;
            let masked = if handler.is_some() { 0 } else { INSREM_BITS };
            self.reg(TMIO_MASK).modify(|v| v & !INSREM_BITS | masked);
            self.reg(TMIO_STAT).write(!INSREM_BITS);
        });
    }

    /// Sets the function that runs in interrupt mode when the card raises its interrupt.
    ///
    /// The interrupt stays off until [`Self::ack_card_irq`].
    #[doc(alias("tmioSetPortCardIrqHandler", "TmioCardIrqHandler"))]
    pub fn set_card_irq_handler(&self, handler: Option<fn()>) {
        self.state.with(|s| {
            s.on_card_irq = handler;
            if !s.card_irq_deferred {
                self.enable_card_irq(handler.is_some());
            }
        });
    }

    /// Allows the next interrupt of the card.
    #[doc(alias = "tmioAckPortCardIrq")]
    pub fn ack_card_irq(&self) {
        self.state.with(|s| self.ack(s));
    }

    fn ack(&self, s: &mut State) {
        if !s.card_irq_deferred || s.card_ack_deferred {
            return;
        }
        if s.active.is_some() {
            s.card_ack_deferred = true;
            return;
        }
        s.card_irq_deferred = false;
        if s.on_card_irq.is_some() {
            self.reg(TMIO_SDIO_STAT).write(!1);
            self.enable_card_irq(true);
        }
    }

    #[doc(alias = "tmioIrqHandler")]
    fn irq(&self) {
        let card = self.state.with(|s| {
            let pending = !self.reg(TMIO_SDIO_MASK).read() & self.reg(TMIO_SDIO_STAT).read() & 1;
            if pending == 0 {
                return None;
            }
            s.card_irq_deferred = true;
            self.enable_card_irq(false);
            s.on_card_irq
        });
        if let Some(handler) = card {
            handler();
        }

        let changed = !self.reg(TMIO_MASK).read() & self.reg(TMIO_STAT).read() & INSREM_BITS;
        if changed != 0 {
            self.reg(TMIO_STAT).write(!changed);
            if let Some(handler) = self.state.with(|s| s.on_insert) {
                handler(changed & TMIO_STAT_PORT0_INSERT as u16 != 0);
            }
        }

        let done = self.state.with(|s| {
            s.active.as_mut().is_some_and(|active| {
                self.advance(active);
                active.is_done()
            })
        });
        if done {
            self.done.unblock_one(Match::Value(0));
        }
    }

    /// Whether a FIFO is ready for the next block.
    fn wants_block(&self) -> bool {
        let fifo16 = !self.reg(TMIO_MASK + 2).read() & (FIFO16_RECV | FIFO16_SEND);
        if fifo16 == 0 {
            let status = self.reg(TMIO_CNT32).read() ^ TMIO_CNT32_STAT_NOT_SEND as u16;
            // The enable bits are three above the status bits.
            let ready = status & status >> 3;
            ready & (TMIO_CNT32_STAT_RECV | TMIO_CNT32_STAT_NOT_SEND) as u16 != 0
        } else {
            let ready = self.reg(TMIO_STAT + 2).read() & fifo16;
            if ready != 0 {
                self.reg(TMIO_STAT + 2).write(!ready);
            }
            ready != 0
        }
    }

    fn advance(&self, active: &mut Active) {
        if active.pending_blocks != 0
            && let Some(mut transfer) = active.transfer
            && self.wants_block()
        {
            // SAFETY: `run` keeps the transfer borrowed until it removes `active`.
            #[allow(unsafe_code)]
            unsafe { transfer.as_mut() }.block();
            active.pending_blocks -= 1;
        }

        let bits = self.status() & !tmio32(self.index, TMIO_MASK).read() & TX_BITS;
        self.write32(TMIO_STAT, !bits);
        active.errors |= bits & ERROR_BITS;
        if active.errors != 0 {
            active.pending_blocks = 0;
            self.reg(TMIO_CNT32).modify(|v| v | TMIO_CNT32_FIFO_CLEAR as u16);
        } else if bits & TMIO_STAT_CMD_RESPEND != 0 {
            active.responded = true;
            let regs =
                core::array::from_fn(|i| tmio32(self.index, TMIO_CMDRESP + 4 * i as u32).read());
            active.response = Response::from_regs(active.cmd, regs);
        }
    }

    fn apply_port(&self, current: &mut Option<Port>, port: Port) {
        let old = current.replace(port);
        if old.is_none_or(|p| p.num != port.num) {
            self.reg(TMIO_PORTSEL).modify(|v| v & !3 | tmio_portsel_port(port.num.into()) as u16);
        }
        if old.is_none_or(|p| p.width != port.width) {
            let one_line = TMIO_OPTION_BUS_WIDTH1 as u16;
            let width = if port.width == 1 { one_line } else { 0 };
            self.reg(TMIO_OPTION).modify(|v| v & !one_line | width);
        }
        if old.is_none_or(|p| p.clock != port.clock) {
            const SETTINGS: u16 = (tmio_clkctl_div(0xff) | TMIO_CLKCTL_AUTO) as u16;
            const ENABLE: u16 = TMIO_CLKCTL_ENABLE as u16;
            let clock = self.reg(TMIO_CLKCTL);
            clock.modify(|v| v & !ENABLE);
            clock.modify(|v| v & !SETTINGS | port.clock & SETTINGS);
            clock.modify(|v| v | ENABLE);
        }
    }

    /// Runs a command and moves its data with `transfer`.
    #[doc(alias = "tmioTransact")]
    pub(crate) fn run(
        &self,
        port: Port,
        cmd: u32,
        arg: u32,
        (block_size, num_blocks): (u16, u16),
        mut transfer: Option<&mut dyn Transfer>,
    ) -> Result<Response, Error> {
        let mut current = self.port.lock();
        let _guard = IrqGuard::new();

        while self.status() & TMIO_STAT_CMD_BUSY != 0 {
            thread::sleep_us(1000);
        }

        if let Some(transfer) = &mut transfer {
            transfer.start();
        }
        let fifo = transfer.as_ref().and_then(|t| t.fifo());
        let raw = transfer.as_mut().map(|t| {
            // SAFETY: only the lifetime changes. The pointer is gone before this function ends.
            #[allow(unsafe_code)]
            unsafe {
                transmute::<NonNull<dyn Transfer + '_>, NonNull<dyn Transfer>>(NonNull::from(
                    &mut **t,
                ))
            }
        });

        let has_card_irq = self.state.with(|s| {
            s.active = Some(Active {
                cmd,
                errors: 0,
                response: Response::default(),
                responded: false,
                pending_blocks: if fifo.is_some() { num_blocks } else { 0 },
                transfer: raw,
            });
            port.num == 0 && !s.card_irq_deferred && s.on_card_irq.is_some()
        });
        if has_card_irq {
            self.enable_card_irq(false);
        }
        self.apply_port(&mut current, port);
        if tmio_cmd_index(cmd) == 0 {
            // GO_IDLE needs the clock for a while before it.
            thread::sleep_us(1000);
        }

        let is_read = cmd & TMIO_CMD_TX_READ != 0;
        let mut irq32 = 0;
        let mut irq16 = 0;
        if cmd & TMIO_CMD_TX != 0 {
            let auto_stop = if cmd & TMIO_CMD_TX_MULTI != 0 { TMIO_STOP_AUTO_STOP } else { 0 };
            const STOP: u16 = (TMIO_STOP_DO_STOP | TMIO_STOP_AUTO_STOP) as u16;
            self.reg(TMIO_STOP).modify(|v| v & !STOP | auto_stop as u16);
            self.reg(TMIO_BLKLEN).write(block_size);
            self.reg(TMIO_BLKCNT).write(num_blocks);
            self.reg(TMIO_BLKLEN32).write(block_size);
            self.reg(TMIO_BLKCNT32).write(num_blocks);
            match fifo {
                Some(Fifo::Bits32) => {
                    irq32 = if is_read { TMIO_CNT32_IE_RECV } else { TMIO_CNT32_IE_SEND } as u16;
                    let clear = TMIO_CNT32_FIFO_CLEAR as u16;
                    self.reg(TMIO_CNT32).modify(|v| v | irq32 | clear);
                }
                Some(Fifo::Bits16) => {
                    irq16 = if is_read { FIFO16_RECV } else { FIFO16_SEND };
                    self.reg(TMIO_CNT32).modify(|v| v & !TMIO_CNT32_ENABLE as u16);
                    self.reg(TMIO_FIFOCTL).write(TMIO_FIFOCTL_MODE16 as u16);
                    self.reg(TMIO_STAT + 2).write(!irq16);
                    self.reg(TMIO_MASK + 2).modify(|v| v & !irq16);
                }
                None => {}
            }
        }

        self.write32(TMIO_STAT, !TX_BITS);
        self.modify32(TMIO_MASK, |v| v & !TX_BITS);
        self.write32(TMIO_CMDARG, arg);
        self.reg(TMIO_CMD).write(cmd as u16);

        while !self.state.with(|s| s.active.as_ref().is_some_and(Active::is_done)) {
            self.done.block(0);
        }

        self.modify32(TMIO_MASK, |v| v | TX_BITS);
        if irq32 != 0 {
            self.reg(TMIO_CNT32).modify(|v| v & !irq32);
        }
        if irq16 != 0 {
            self.reg(TMIO_STAT + 2).write(!irq16);
            self.reg(TMIO_MASK + 2).modify(|v| v | irq16);
            self.reg(TMIO_CNT32).modify(|v| v | TMIO_CNT32_ENABLE as u16);
            self.reg(TMIO_FIFOCTL).write(TMIO_FIFOCTL_MODE32 as u16);
        }
        if has_card_irq {
            self.enable_card_irq(true);
        }

        let active = self.state.with(|s| {
            let active = s.active.take();
            if core::mem::take(&mut s.card_ack_deferred) {
                self.ack(s);
            }
            active
        });
        let (mut errors, response) =
            active.map_or((0, Response::default()), |a| (a.errors, a.response));
        if let Some(transfer) = &mut transfer {
            errors |= transfer.finish(errors == 0);
        }
        compiler_barrier();
        if errors == 0 { Ok(response) } else { Err(Error(errors)) }
    }

    /// Bus address of the 32-bit FIFO.
    pub(crate) fn fifo_addr(&self) -> u32 {
        tmio_fifo(self.index).addr()
    }

    fn fifo16(&self) -> Reg<u16> {
        self.reg(TMIO_FIFO16)
    }

    /// DMA works on whole words.
    fn can_use_dma(buffer: &[u8], block_size: usize) -> bool {
        block_size >= MIN_FIFO32_BLOCK
            && block_size.is_multiple_of(4)
            && (buffer.as_ptr() as usize).is_multiple_of(4)
    }
}

/// Uses DMA for aligned buffers with blocks of at least 128 bytes, and the processor otherwise.
impl Host for Tmio {
    fn transact(&self, port: Port, cmd: u32, arg: u32, data: Data<'_>) -> Result<Response, Error> {
        let blocks = data.blocks().ok_or(Error::INVALID_REQUEST)?;
        let block_words = u32::from(blocks.0) / 4;
        let words = block_words * u32::from(blocks.1);
        let dma = |src, dst| Dma { controller: self, src, dst, block_words, words };
        match data {
            Data::None => self.run(port, cmd, arg, blocks, None),
            Data::Read { buffer, block_size } if Self::can_use_dma(buffer, block_size) => {
                let dst = (buffer.as_mut_ptr() as usize as u32, NdmaMode::Increment);
                let src = (self.fifo_addr(), NdmaMode::Fixed);
                self.run(port, cmd, arg, blocks, Some(&mut dma(src, dst)))
            }
            Data::Write { buffer, block_size } if Self::can_use_dma(buffer, block_size) => {
                let src = (buffer.as_ptr() as usize as u32, NdmaMode::Increment);
                let dst = (self.fifo_addr(), NdmaMode::Fixed);
                self.run(port, cmd, arg, blocks, Some(&mut dma(src, dst)))
            }
            Data::Read { buffer, block_size } => {
                let blocks_left = buffer.chunks_mut(block_size);
                let mut read = CpuRead { fifo: self.fifo16(), blocks: blocks_left };
                self.run(port, cmd, arg, blocks, Some(&mut read))
            }
            Data::Write { buffer, block_size } => {
                let blocks_left = buffer.chunks(block_size);
                let mut write = CpuWrite { fifo: self.fifo16(), blocks: blocks_left };
                self.run(port, cmd, arg, blocks, Some(&mut write))
            }
        }
    }

    fn sleep_us(&self, us: u32) {
        thread::sleep_us(us);
    }
}

struct CpuRead<'a> {
    fifo: Reg<u16>,
    blocks: core::slice::ChunksMut<'a, u8>,
}

// SAFETY: the FIFO register is not tied to a thread.
#[allow(unsafe_code)]
unsafe impl Send for CpuRead<'_> {}

impl Transfer for CpuRead<'_> {
    fn fifo(&self) -> Option<Fifo> {
        Some(Fifo::Bits16)
    }

    #[doc(alias = "tmioXferRecvByCpu")]
    fn block(&mut self) {
        for bytes in self.blocks.next().into_iter().flat_map(|b| b.chunks_mut(2)) {
            bytes.copy_from_slice(&self.fifo.read().to_le_bytes()[..bytes.len()]);
        }
    }

    fn finish(&mut self, _: bool) -> u32 {
        0
    }
}

struct CpuWrite<'a> {
    fifo: Reg<u16>,
    blocks: core::slice::Chunks<'a, u8>,
}

// SAFETY: as for `CpuRead`.
#[allow(unsafe_code)]
unsafe impl Send for CpuWrite<'_> {}

impl Transfer for CpuWrite<'_> {
    fn fifo(&self) -> Option<Fifo> {
        Some(Fifo::Bits16)
    }

    #[doc(alias = "tmioXferSendByCpu")]
    fn block(&mut self) {
        for bytes in self.blocks.next().into_iter().flat_map(|b| b.chunks(2)) {
            let high = bytes.get(1).copied().unwrap_or(0);
            self.fifo.write(u16::from_le_bytes([bytes[0], high]));
        }
    }

    fn finish(&mut self, _: bool) -> u32 {
        0
    }
}

/// Transfer that the controller itself drives.
///
/// Only [`Tmio::transact`] makes one, from a buffer that it keeps borrowed.
struct Dma<'a> {
    controller: &'a Tmio,
    src: (u32, NdmaMode),
    dst: (u32, NdmaMode),
    block_words: u32,
    words: u32,
}

impl Transfer for Dma<'_> {
    fn fifo(&self) -> Option<Fifo> {
        None
    }

    fn start(&mut self) {
        let Tmio { dma_channel, dma_timing, .. } = *self.controller;
        let flags = ndma_timing(dma_timing as u32) | ndma_tx_mode(NdmaTxMode::Timing as u32);
        // SAFETY: the transfer covers the borrowed buffer, and `finish` waits for its end.
        #[allow(unsafe_code)]
        unsafe {
            setup_dma(dma_channel, self.src, self.dst, self.block_words, self.words, flags);
            ndma::control(dma_channel).modify(|v| v | NDMA_START);
        }
    }

    fn finish(&mut self, ok: bool) -> u32 {
        // After these, the rest of the data does not come, and the DMA would wait forever.
        const DATA_ERRORS: u32 =
            TMIO_STAT_BAD_CRC | TMIO_STAT_BAD_STOP_BIT | TMIO_STAT_DATA_TIMEOUT;
        let channel = self.controller.dma_channel;
        let mut errors = 0;
        while ok && errors == 0 && ndma::is_busy(channel) {
            errors = self.controller.status() & DATA_ERRORS;
        }
        // SAFETY: only stops the transfer.
        #[allow(unsafe_code)]
        unsafe {
            ndma::control(channel).write(0)
        };
        errors
    }
}

/// Programs a channel without starting it.
///
/// # Safety
///
/// The transfer has to stay inside memory that belongs to the caller until it ends.
#[allow(unsafe_code)]
pub(crate) unsafe fn setup_dma(
    channel: usize,
    (src, src_mode): (u32, NdmaMode),
    (dst, dst_mode): (u32, NdmaMode),
    unit_words: u32,
    total_words: u32,
    flags: u32,
) {
    // SAFETY: the caller upholds the requirements.
    unsafe {
        ndma::source(channel).write(src);
        ndma::dest(channel).write(dst);
        ndma::block_timer(channel).write(0);
        ndma::total_count(channel).write(total_words);
        ndma::word_count(channel).write(unit_words);
        ndma::control(channel).write(
            ndma_dst_mode(dst_mode as u32)
                | ndma_src_mode(src_mode as u32)
                | ndma_blk_words(unit_words)
                | flags,
        );
    }
}
