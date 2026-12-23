// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

use super::MicMode;
use crate::{
    codec,
    pxi::{self, Channel},
    spi,
    sync::Mailbox,
    thread::{self, SpawnError, Stack},
    tsc,
};
use calico_abi::{
    irq::{IRQ_NDMA0, IRQ_TIMER0},
    mic::*,
    mm::MM_IO,
    ndma::*,
    packet::{MicCmd, MicCmdType},
    timer::*,
    tsc::TscChannel,
};
use calico_hw::{cell::IrqCell, cpu::IrqGuard, irq, ndma, regs::*};

const DMA_CHANNEL: usize = 0;
const TIMER: usize = 0;

/// Marks the address of a finished buffer among the commands.
const FINISHED: u32 = 1 << 31;

struct State {
    is_active: bool,
    use_dma: bool,
    /// Timer prescaler, or a [`MicRate`] for DMA.
    div: u16,
    timer: u16,
    is_16bit: bool,
    /// Last sample, for when there is no new one.
    latch: u16,
    /// Buffer that is being filled, and the one after it unless this is 0.
    front: u32,
    back: u32,
    /// In samples.
    pos: u32,
    len: u32,
}

/// Command whose extra words have not arrived yet.
struct Incoming {
    header: u32,
    missing: usize,
    args: [u32; 2],
}

static STATE: IrqCell<State> = IrqCell::new(State {
    is_active: false,
    use_dma: false,
    div: 0,
    timer: 0,
    is_16bit: false,
    latch: 0,
    front: 0,
    back: 0,
    pos: 0,
    len: 0,
});
static INCOMING: IrqCell<Incoming> = IrqCell::new(Incoming { header: 0, missing: 0, args: [0; 2] });
static STACK: Stack<1024> = Stack::new();
static MAILBOX: Mailbox<4> = Mailbox::new();

/// Records for the ARM9 in a thread of its own.
#[doc(alias = "micStartServer")]
pub fn start_server(thread_prio: u8) -> Result<(), SpawnError> {
    // The thread never ends, so nobody needs its handle.
    thread::spawn(&STACK, thread_prio, serve).map(drop)
}

fn start_micex(rate_div: u32, flags: u32) {
    REG_MICEX_CNT.write(MICEX_CNT_CLEAR_FIFO as u16);
    REG_MICEX_CNT.write((flags | micex_cnt_rate_div(rate_div) | MICEX_CNT_ENABLE) as u16);
}

fn read_sample_ds() -> Option<u16> {
    let mut bus = spi::try_lock()?;
    Some(tsc::read_channel12(&mut bus, TscChannel::AUX) << 4 ^ 0x8000)
}

fn read_sample_dsi() -> Option<u16> {
    if u32::from(REG_MICEX_CNT.read()) & MICEX_CNT_FIFO_EMPTY != 0 {
        return None;
    }
    let sample = REG_MICEX_DATA.read() as u16;
    REG_MICEX_CNT.write(0);
    start_micex(0, 0);
    Some(sample)
}

/// Goes on to the next buffer, and returns its address or 0.
fn finish_buffer() -> u32 {
    let (finished, next) = STATE.with(|s| {
        core::mem::swap(&mut s.front, &mut s.back);
        (s.back, s.front)
    });
    MAILBOX.try_send(FINISHED | finished);
    next
}

fn on_timer() {
    let sample = if codec::is_dsi_mode() { read_sample_dsi() } else { read_sample_ds() };
    let is_full = STATE.with(|s| {
        s.latch = sample.unwrap_or(s.latch);
        // SAFETY: the ARM9 reserved the buffer for recordings, and `pos` is less than its length.
        #[allow(unsafe_code)]
        unsafe {
            if s.is_16bit {
                (s.front as usize as *mut u16).add(s.pos as usize).write_volatile(s.latch);
            } else {
                let sample = (s.latch >> 8) as u8;
                (s.front as usize as *mut u8).add(s.pos as usize).write_volatile(sample);
            }
        }
        s.pos += 1;
        let is_full = s.pos == s.len;
        if is_full {
            s.pos = 0;
        }
        is_full
    });
    if is_full && finish_buffer() == 0 {
        irq::disable(IRQ_TIMER0);
        timer_control(TIMER).write(0);
    }
}

fn on_dma() {
    match finish_buffer() {
        0 => {
            irq::disable(IRQ_NDMA0);
            REG_MICEX_CNT.write(0);
        }
        // SAFETY: the ARM9 reserved the buffer for recordings, and the size stays the same.
        #[allow(unsafe_code)]
        next => unsafe {
            ndma::dest(DMA_CHANNEL).write(next);
            ndma::control(DMA_CHANNEL).modify(|v| v | NDMA_START);
        },
    }
}

fn on_message(data: u32) {
    let complete = INCOMING.with(|s| {
        if s.missing == 0 {
            s.missing = (data >> 26) as usize;
            s.header = data & 0x3ff_ffff;
        } else {
            s.args.rotate_left(1);
            s.args[1] = data;
            s.missing -= 1;
        }
        (s.missing == 0).then_some(s.header)
    });
    if let Some(command) = complete {
        MAILBOX.try_send(command);
    }
}

/// Returns whether the setting changed, which is impossible during a recording.
fn configure(use_dma: bool, div: u32, timer: u32) -> bool {
    STATE.with(|s| {
        if s.is_active {
            return false;
        }
        s.use_dma = use_dma;
        s.div = div as u16;
        s.timer = timer as u16;
        true
    })
}

/// Returns the size of the recording in bytes, or 0 if it cannot start.
fn start(is_16bit: bool, mode: MicMode, [mut addr, mut size]: [u32; 2]) -> u32 {
    let (is_active, use_dma, div, timer) = STATE.with(|s| (s.is_active, s.use_dma, s.div, s.timer));
    if is_active {
        return 0;
    }
    if use_dma {
        addr &= !3;
        size &= !31;
    } else if is_16bit {
        addr &= !1;
        size &= !1;
    }
    if size == 0 {
        return 0;
    }
    STATE.with(|s| {
        s.front = addr;
        s.back = match mode {
            MicMode::OneShot => 0,
            MicMode::Repeat => addr,
            MicMode::DoubleBuffer => addr + size,
        };
        s.latch = 0;
        s.is_16bit = is_16bit;
        s.pos = 0;
        s.len = if is_16bit { size / 2 } else { size };
        s.is_active = true;
    });
    if use_dma {
        REG_MICEX_CNT.write(0);
        // SAFETY: the ARM9 reserved the buffer for recordings.
        #[allow(unsafe_code)]
        unsafe {
            ndma::source(DMA_CHANNEL).write(calico_abi::io::arm7::IO_MICEX_DATA + MM_IO);
            ndma::dest(DMA_CHANNEL).write(addr);
            ndma::block_timer(DMA_CHANNEL).write(0);
            ndma::total_count(DMA_CHANNEL).write(size / 4);
            ndma::word_count(DMA_CHANNEL).write(8);
            ndma::control(DMA_CHANNEL).write(
                ndma_dst_mode(NdmaMode::Increment as u32)
                    | ndma_src_mode(NdmaMode::Fixed as u32)
                    | ndma_blk_words(8)
                    | ndma_timing(ndma::NdmaTiming::MicData as u32)
                    | ndma_tx_mode(NdmaTxMode::Timing as u32)
                    | NDMA_IRQ_ENABLE
                    | NDMA_START,
            );
        }
        irq::set(IRQ_NDMA0, on_dma);
        irq::enable(IRQ_NDMA0);
        start_micex(div.into(), MICEX_CNT_NO_R);
    } else {
        timer_control(TIMER).write(0);
        timer_count(TIMER).write(timer.wrapping_neg());
        irq::set(IRQ_TIMER0, on_timer);
        irq::enable(IRQ_TIMER0);
        if codec::is_dsi_mode() {
            REG_MICEX_CNT.write(0);
            // With both sides on, every sample has a word of its own.
            start_micex(0, 0);
        }
        timer_control(TIMER).write(div | (TIMER_ENABLE_IRQ | TIMER_ENABLE) as u16);
    }
    size
}

fn stop() {
    let _guard = IrqGuard::new();
    let (was_active, use_dma) =
        STATE.with(|s| (core::mem::replace(&mut s.is_active, false), s.use_dma));
    if !was_active {
        return;
    }
    if use_dma {
        irq::disable(IRQ_NDMA0);
        REG_MICEX_CNT.write(0);
        // SAFETY: this stops the transfer.
        #[allow(unsafe_code)]
        unsafe {
            ndma::control(DMA_CHANNEL).write(0)
        };
    } else {
        irq::disable(IRQ_TIMER0);
        timer_control(TIMER).write(0);
    }
}

fn serve() -> i32 {
    pxi::set_handler(Channel::Mic, Some(&on_message));
    loop {
        let message = MAILBOX.recv();
        if message & FINISHED != 0 {
            pxi::send(Channel::Mic, message & !FINISHED);
            continue;
        }
        let command = MicCmd(message);
        let imm = command.immediate();
        let (div, timer) = (imm & 3, imm >> 2 & 0xffff);
        let reply = match command.kind() {
            Some(MicCmdType::SetCpuTimer) => configure(false, div, timer).into(),
            Some(MicCmdType::SetDmaRate) if codec::is_dsi_mode() => configure(true, div, 0).into(),
            // The mixer runs at 1/1024 of the system clock.
            Some(MicCmdType::SetDmaRate) => configure(false, TIMER_PRESCALER_1024, 1 + div).into(),
            Some(MicCmdType::Start) => {
                let mode = MicMode::from_raw(imm >> 1 & 3).unwrap_or(MicMode::OneShot);
                start(imm & 1 != 0, mode, INCOMING.with(|s| s.args))
            }
            Some(MicCmdType::Stop) => {
                stop();
                0
            }
            None => 0,
        };
        pxi::reply(Channel::Mic, reply);
    }
}
