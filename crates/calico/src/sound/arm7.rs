// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

use super::{FIRST_PSG_CHANNEL, InputBuffer, Pcm, Samples};
use crate::{
    pm::{self, EventHandler, PmEvent},
    pxi::{self, Channel},
    sync::Mailbox,
    thread::{self, JoinHandle, SpawnError, Stack},
    tick::{TickTask, ticks_from_hz},
};
use calico_abi::{mm::MM_MAINRAM, packet::*, pm::arm7::POWCNT_SOUND, sound::*};
use calico_hw::{bios, cell::IrqCell, cpu::IrqGuard, mem::TRANSFER, regs::*, shared_field};

const CHANNELS: usize = SOUND_NUM_CHANNELS as usize;

/// Sets the main volume, 0 to 127.
#[doc(alias = "soundSetMixerVolume")]
pub fn set_mixer_volume(volume: u32) {
    REG_SOUNDCNTVOL.write(volume as u8 & 0x7f);
}

/// Sets the mixer to a value of [`sound_mixer_config`].
#[doc(alias("soundSetMixerConfig", "soundSetMixerConfigDirect"))]
pub fn set_mixer_config(config: u32) {
    const MASK: u16 = soundcnt_mixer_cfg(0x3f) as u16;
    REG_SOUNDCNT.modify(|v| v & !MASK | soundcnt_mixer_cfg(config) as u16);
}

/// Volume, divider and pan bits of a channel.
fn output_bits(volume: u32, div: SoundVolDiv, pan: u32) -> u32 {
    soundxcnt_vol(volume) | soundxcnt_vol_div(div as u32) | soundxcnt_pan(pan)
}

/// Prepares a stopped channel for samples.
///
/// The volume and the pan go up to 127. [`sound_timer_from_hz`] calculates the timer.
#[doc(alias = "soundChPreparePcm")]
pub fn prepare_pcm(ch: usize, volume: u32, div: SoundVolDiv, pan: u32, timer: u16, pcm: &Pcm) {
    sound_cnt(ch).write(
        output_bits(volume, div, pan)
            | soundxcnt_mode(pcm.mode as u32)
            | soundxcnt_fmt(pcm.fmt as u32),
    );
    let words = pcm.loop_words();
    // SAFETY: `Samples` guarantees that the memory stays valid, and the loop lies inside of it.
    #[allow(unsafe_code)]
    unsafe {
        sound_source(ch).write(pcm.samples.addr);
        sound_loop_start(ch).write(pcm.loop_start);
        sound_len(ch).write(words);
    }
    set_timer(ch, timer);
}

/// Prepares a channel from [`FIRST_PSG_CHANNEL`] on for a square wave, or for noise with the last
/// two.
#[doc(alias = "soundChPreparePsg")]
pub fn prepare_psg(
    ch: usize,
    volume: u32,
    div: SoundVolDiv,
    pan: u32,
    timer: u16,
    duty: SoundDuty,
) {
    sound_cnt(ch).write(
        output_bits(volume, div, pan)
            | soundxcnt_duty(duty as u32)
            | soundxcnt_fmt(SoundFmt::Psg as u32),
    );
    set_timer(ch, timer);
}

#[doc(alias = "soundChStart")]
pub fn start_channel(ch: usize) {
    sound_cnt(ch).modify(|v| v | SOUNDxCNT_ENABLE);
}

#[doc(alias = "soundChStop")]
pub fn stop_channel(ch: usize) {
    sound_cnt(ch).modify(|v| v & !SOUNDxCNT_ENABLE);
}

#[doc(alias = "soundChIsActive")]
pub fn is_active(ch: usize) -> bool {
    sound_cnt(ch).read() & SOUNDxCNT_ENABLE != 0
}

/// Sets the volume of a channel, 0 to 127 before the divider.
#[doc(alias = "soundChSetVolume")]
pub fn set_volume(ch: usize, volume: u32, div: SoundVolDiv) {
    sound_vol(ch).write((soundxcnt_vol(volume) | soundxcnt_vol_div(div as u32)) as u16);
}

/// Sets the position of a channel, 0 (left) to 127.
#[doc(alias = "soundChSetPan")]
pub fn set_pan(ch: usize, pan: u32) {
    calico_hw::regs::sound_pan(ch).write(pan as u8 & 0x7f);
}

/// Sets the rate of a channel, see [`sound_timer_from_hz`].
#[doc(alias = "soundChSetTimer")]
pub fn set_timer(ch: usize, timer: u16) {
    calico_hw::regs::sound_timer(ch).write(timer.wrapping_neg());
}

/// Sets the shape of a square wave.
#[doc(alias = "soundChSetDuty")]
pub fn set_duty(ch: usize, duty: SoundDuty) {
    sound_cnt(ch).modify(|v| v & !soundxcnt_duty(7) | soundxcnt_duty(duty as u32));
}

/// Prepares a stopped capture unit with a value of [`sound_capture_config`].
#[doc(alias("soundPrepareCap", "soundPrepareCapDirect"))]
pub fn prepare_capture(unit: usize, config: u32, buffer: InputBuffer) {
    // SAFETY: `InputBuffer` reserves the memory for this.
    #[allow(unsafe_code)]
    unsafe {
        set_capture(unit, config, buffer.addr(), buffer.words())
    };
}

/// # Safety
///
/// The capture unit has to be allowed to write to the memory until it is stopped.
#[allow(unsafe_code)]
unsafe fn set_capture(unit: usize, config: u32, addr: u32, words: u32) {
    sound_capture_cnt(unit).write(sndcapxcnt_cfg(config) as u8);
    // SAFETY: the caller upholds the requirements.
    unsafe {
        sound_capture_dest(unit).write(addr);
        sound_capture_len(unit).write(words as u16);
    }
}

/// Starts the capture units in the mask.
#[doc(alias = "soundCapStart")]
pub fn start_captures(units: u32) {
    REG_SNDCAPCNT.modify(|v| v | sound_expand_capture_mask(units));
}

#[doc(alias = "soundCapStop")]
pub fn stop_captures(units: u32) {
    REG_SNDCAPCNT.modify(|v| v & !sound_expand_capture_mask(units));
}

/// Starts the channels and capture units in the masks at the same time.
pub fn start(channels: u16, captures: u32) {
    let _guard = IrqGuard::new();
    (0..CHANNELS).filter(|ch| channels & 1 << ch != 0).for_each(start_channel);
    start_captures(captures);
}

pub fn stop(channels: u16, captures: u32) {
    let _guard = IrqGuard::new();
    (0..CHANNELS).filter(|ch| channels & 1 << ch != 0).for_each(stop_channel);
    stop_captures(captures);
}

const MAIL_EXIT: u32 = 0;
const MAIL_WAKEUP: u32 = 1;
const MAIL_TIMER: u32 = 2;

struct State {
    /// Value of `SOUNDCNT`. The enable bit tells whether the hardware is on.
    config: u16,
    /// Words that the ARM9 has not got back yet.
    credits: u32,
    /// The mixer stays on in sleep mode.
    mixer_sleep_lock: bool,
    update_timer: Option<TickTask>,
    server: Option<JoinHandle>,
}

static STATE: IrqCell<State> = IrqCell::new(State {
    config: 0,
    credits: 0,
    mixer_sleep_lock: false,
    update_timer: None,
    server: None,
});
static STACK: Stack<1024> = Stack::new();
static EVENTS: Mailbox<4> = Mailbox::new();
static COMMANDS: Mailbox<{ SOUND_NUM_CREDITS as usize }> = Mailbox::new();
static PM_HANDLER: EventHandler = EventHandler::new(&on_pm_event);

/// Runs commands of the ARM9 in a thread of its own.
#[doc(alias = "soundStartServer")]
pub fn start_server(thread_prio: u8) -> Result<(), SpawnError> {
    let server = thread::create(&STACK, thread_prio, serve)?;
    let thread = server.thread();
    STATE.with(|s| s.server = Some(server));
    thread.start();
    Ok(())
}

fn is_enabled() -> bool {
    STATE.with(|s| s.config & SOUNDCNT_ENABLE as u16 != 0)
}

#[cold]
#[inline(never)]
fn set_enabled(enable: bool) {
    if enable == is_enabled() {
        return;
    }
    let config = SOUNDCNT_ENABLE as u16;
    if enable {
        pm::power_on(POWCNT_SOUND);
        pm::set_sound_amp(true);
        bios::sound_bias(true, 0x80);
        REG_SOUNDCNT.write(STATE.with(|s| {
            s.config |= config;
            s.config
        }));
    } else {
        let keep_mixer = STATE.with(|s| {
            s.config = REG_SOUNDCNT.read() & !config;
            s.mixer_sleep_lock
        });
        REG_SOUNDCNT.write(if keep_mixer { config } else { 0 });
        bios::sound_bias(false, 0x80);
        pm::set_sound_amp(false);
        if !keep_mixer {
            pm::power_off(POWCNT_SOUND);
        }
    }
}

fn reset_channels() {
    REG_SNDCAPCNT.write(0);
    (0..CHANNELS).for_each(|ch| sound_cnt(ch).write(0));
}

fn publish_state() {
    let active = (0..CHANNELS).filter(|ch| is_active(*ch)).fold(0, |mask, ch| mask | 1 << ch);
    shared_field!(TRANSFER, sound_active_ch_mask).write(active);
}

fn on_command(data: u32) {
    COMMANDS.try_send(data);
    // One wakeup is enough for everything that is waiting. If the mailbox is full, the server is
    // awake anyway.
    if EVENTS.is_empty() {
        EVENTS.try_send(MAIL_WAKEUP);
    }
}

fn on_timer() {
    EVENTS.try_send(MAIL_TIMER);
}

#[cold]
fn on_pm_event(event: PmEvent) {
    match event {
        PmEvent::OnSleep => set_enabled(false),
        PmEvent::OnWakeup => set_enabled(true),
        PmEvent::OnReset => {
            while !EVENTS.try_send(MAIL_EXIT) {
                thread::sleep_us(1000);
            }
            if let Some(server) = STATE.with(|s| s.server.take()) {
                server.join();
            }
        }
    }
}

fn serve() -> i32 {
    pxi::set_handler(Channel::Sound, Some(&on_command));
    STATE.with(|s| s.config = soundcnt_vol(0x7f) as u16);
    set_enabled(true);
    reset_channels();
    pm::add_event_handler(&PM_HANDLER);
    loop {
        let event = EVENTS.recv();
        if event == MAIL_EXIT {
            break;
        }
        process_commands(event == MAIL_TIMER);
        publish_state();
    }
    reset_channels();
    0
}

#[inline(never)]
fn process_commands(mut return_credits: bool) {
    while let Some(message) = COMMANDS.try_recv() {
        let words = (message >> 26) as usize;
        let command = SoundCmd(if words == 0 { message } else { message & 0x3ff_ffff });
        return_credits |= command.updates_credits();
        // No command has more than this, and the rest is dropped.
        let mut args = [0; 4];
        for i in 0..words {
            let word = COMMANDS.recv();
            if let Some(arg) = args.get_mut(i) {
                *arg = word;
            }
        }
        STATE.with(|s| s.credits += 1 + words as u32);
        run_command(command, args);
    }
    if return_credits {
        let credits = STATE.with(|s| core::mem::take(&mut s.credits));
        if credits != 0 {
            let event = SoundEvent::new(SoundEventType::UpdateCredits, credits);
            pxi::send(Channel::Sound, event.0);
        }
    }
}

fn run_command(command: SoundCmd, args: [u32; 4]) {
    use SoundCmdType::*;

    let Some(kind) = command.kind() else { return };
    let imm = command.immediate();
    if !matches!(kind, Synchronize | SetPower) && !is_enabled() {
        return;
    }
    let ch = (imm & 0xf) as usize;
    let psg = (FIRST_PSG_CHANNEL + (imm & 7)) as usize;
    // The masks keep these inside the valid range.
    let vol_div = |raw| SoundVolDiv::from_raw(raw).unwrap_or(SoundVolDiv::Div1);
    let duty = |raw| SoundDuty::from_raw(raw).unwrap_or(SoundDuty::Percent0);
    match kind {
        Synchronize => {
            publish_state();
            pxi::reply(Channel::Sound, 0);
        }
        SetPower => set_enabled(imm & 1 != 0),
        SetAutoUpdate => set_auto_update(imm & 1 != 0),
        Start => {
            start(imm as u16, imm >> 16);
            publish_state();
        }
        Stop => {
            stop(imm as u16, imm >> 16);
            publish_state();
        }
        PreparePcm => {
            let a = calico_abi::packet::PreparePcm::decode([args[0], args[1], args[2]]);
            let ch = a.ch as usize;
            // SAFETY: the ARM9 only sends what one of its own `Samples` contains.
            #[allow(unsafe_code)]
            let samples =
                unsafe { Samples::from_raw(MM_MAINRAM + a.sad * 4, a.len + u32::from(a.pnt)) };
            let pcm = Pcm {
                samples,
                fmt: SoundFmt::from_raw(a.fmt).unwrap_or(SoundFmt::Pcm8),
                // The hardware treats the undefined value like this one.
                mode: SoundMode::from_raw(a.mode).unwrap_or(SoundMode::Manual),
                loop_start: a.pnt,
            };
            prepare_pcm(ch, a.vol, vol_div(a.vol_div), imm, a.timer, &pcm);
            if a.start {
                start_now(ch);
            }
        }
        PreparePsg => {
            let a = calico_abi::packet::PreparePsg::decode(args[0]);
            let ch = (FIRST_PSG_CHANNEL + a.ch) as usize;
            prepare_psg(ch, a.vol, vol_div(a.vol_div), imm, a.timer, duty(a.duty));
            if a.start {
                start_now(ch);
            }
        }
        SetVolume => set_volume(ch, imm >> 4, vol_div(imm >> 11 & 3)),
        SetPan => set_pan(ch, imm >> 4),
        SetTimer => set_timer(ch, (imm >> 4) as u16),
        SetDuty => set_duty(psg, duty(imm >> 3 & 7)),
        SetMixerVolume => set_mixer_volume(imm),
        SetMixerConfig => set_mixer_config(imm),
        PrepareCap => {
            // SAFETY: the ARM9 only sends the address and size of an `InputBuffer`.
            #[allow(unsafe_code)]
            unsafe {
                set_capture((imm & 1) as usize, imm >> 1, args[0], args[1])
            };
        }
        SetMixerSleep => STATE.with(|s| s.mixer_sleep_lock = imm & 1 == 0),
        SetChannelMask => {}
    }
}

fn start_now(ch: usize) {
    start_channel(ch);
    let active = shared_field!(TRANSFER, sound_active_ch_mask);
    active.write(active.read() | 1 << ch);
}

#[cold]
#[inline(never)]
fn set_auto_update(enable: bool) {
    if enable == STATE.with(|s| s.update_timer.is_some()) {
        return;
    }
    // One tick more than the rate needs, like the official library.
    let period = ticks_from_hz(SOUND_UPDATE_HZ) + 1;
    let timer = enable.then(|| TickTask::start(&on_timer, 0, period).ok()).flatten();
    drop(STATE.with(|s| core::mem::replace(&mut s.update_timer, timer)));
}
