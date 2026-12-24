// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

use super::{InputBuffer, MicFmt, MicMode, MicRate};
use crate::{
    pxi::{self, Channel},
    sync::{Mailbox, Mutex},
    thread::{self, SpawnError, Stack},
};
use calico_abi::packet::{MicCmd, MicCmdType, mic_div_timer, mic_start};
use calico_hw::{cell::IrqCell, cpu::IrqGuard};

/// Function that gets every finished recording. It runs in a thread of its own.
///
/// With [`MicMode::Repeat`] and [`MicMode::DoubleBuffer`], the ARM7 continues to record during the
/// call, and overwrites this part later.
#[doc(alias = "MicBufferFn")]
pub type Callback = &'static (dyn Fn(InputBuffer) + Sync);

/// The microphone is in use, or the buffer is empty.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Unavailable;

impl core::fmt::Display for Unavailable {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("the microphone is in use, or the buffer is empty")
    }
}

impl core::error::Error for Unavailable {}

struct State {
    callback: Option<Callback>,
    /// The whole buffer, and how many parts it has.
    buffer: Option<(InputBuffer, u32)>,
}

static STATE: IrqCell<State> = IrqCell::new(State { callback: None, buffer: None });
static THREAD_STARTED: Mutex<bool> = Mutex::new(false);
static STACK: Stack<0x2000> = Stack::new();
static FINISHED: Mailbox<2> = Mailbox::new();

fn command(kind: MicCmdType, imm: u32) -> Result<(), Unavailable> {
    let reply = pxi::send_and_receive(Channel::Mic, MicCmd::new(kind, imm).0);
    if reply != 0 { Ok(()) } else { Err(Unavailable) }
}

/// Waits for the server on the ARM7.
#[doc(alias = "micInit")]
pub fn init() {
    pxi::wait_remote(Channel::Mic);
}

/// Sets the sampling rate with a prescaler and a period of a timer, see
/// [`timer_calc_period`](crate::timer::timer_calc_period).
///
/// The ARM7 reads every sample itself, which slows down everything else there. Prefer
/// [`set_dma_rate`] unless you need a special rate.
#[doc(alias = "micSetCpuTimer")]
pub fn set_cpu_timer(prescaler: u32, period: u16) -> Result<(), Unavailable> {
    command(MicCmdType::SetCpuTimer, mic_div_timer(prescaler, period))
}

/// Sets the sampling rate to a preset. The DSi records these without help of the processor, and
/// the DS uses a timer.
#[doc(alias = "micSetDmaRate")]
pub fn set_dma_rate(rate: MicRate) -> Result<(), Unavailable> {
    command(MicCmdType::SetDmaRate, mic_div_timer(rate as u32, 0))
}

fn deliver() -> i32 {
    pxi::set_mailbox(Channel::Mic, &FINISHED);
    loop {
        let addr = FINISHED.recv();
        let (callback, buffer) = STATE.with(|s| (s.callback, s.buffer));
        let (Some(callback), Some((buffer, parts))) = (callback, buffer) else { continue };
        let lines = buffer.words() / InputBuffer::LINE_WORDS as u32 / parts;
        let finished = (0..parts).map(|i| buffer.slice(i * lines, lines));
        // Messages about an earlier recording match nothing.
        if let Some(part) = finished.into_iter().find(|part| part.addr() == addr) {
            callback(part);
        }
    }
}

/// Sets the function that gets the recordings.
#[doc(alias = "micSetCallback")]
pub fn set_callback(callback: Option<Callback>) -> Result<(), SpawnError> {
    STATE.with(|s| s.callback = callback);
    let mut started = THREAD_STARTED.lock();
    if callback.is_some() && !*started {
        // The thread never ends, so nobody needs its handle.
        drop(thread::spawn(&STACK, 0x08, deliver)?);
        *started = true;
    }
    Ok(())
}

/// Starts to record. [`MicMode::DoubleBuffer`] divides the buffer into two halves.
#[doc(alias = "micStart")]
pub fn start(buffer: InputBuffer, fmt: MicFmt, mode: MicMode) -> Result<(), Unavailable> {
    let parts = if mode == MicMode::DoubleBuffer { 2 } else { 1 };
    let lines = buffer.words() / InputBuffer::LINE_WORDS as u32 / parts;
    let buffer = buffer.slice(0, lines * parts);
    let imm = mic_start(fmt == MicFmt::Pcm16, mode as u32);
    let message = MicCmd::new(MicCmdType::Start, imm).0;
    // The first recording cannot be delivered before the state is up to date.
    let _guard = IrqGuard::new();
    let args = [buffer.addr(), buffer.words() / parts * 4];
    if pxi::send_with_data_and_receive(Channel::Mic, message as u16, &args) == 0 {
        return Err(Unavailable);
    }
    STATE.with(|s| s.buffer = Some((buffer, parts)));
    Ok(())
}

/// Stops the recording. A [`MicMode::OneShot`] recording needs this too before the next one.
#[doc(alias = "micStop")]
pub fn stop() {
    pxi::send_and_receive(Channel::Mic, MicCmd::new(MicCmdType::Stop, 0).0);
}
