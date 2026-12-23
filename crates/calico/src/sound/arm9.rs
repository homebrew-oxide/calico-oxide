// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

use super::{FIRST_PSG_CHANNEL, InputBuffer, Pcm};
use crate::{
    pxi::{self, Channel},
    sync::Mutex,
    thread::WaitQueue,
};
use calico_abi::{mm::MM_MAINRAM, packet::*, sound::*};
use calico_hw::{cell::IrqCell, cpu::IrqGuard, mem::TRANSFER, shared_field};
use calico_sched::Match;

/// Words that the ARM7 still has room for.
static CREDITS: IrqCell<u32> = IrqCell::new(0);
static CREDIT_WAITERS: WaitQueue = WaitQueue::new();
static INITIALIZED: Mutex<bool> = Mutex::new(false);
static AUTO_UPDATE: IrqCell<bool> = IrqCell::new(false);

fn on_event(data: u32) {
    let event = SoundEvent(data);
    if event.kind() == Some(SoundEventType::UpdateCredits) {
        CREDITS.with(|c| *c += event.immediate());
        CREDIT_WAITERS.unblock_one(Match::Value(0));
    }
}

/// Waits until the ARM7 has room for a command. Returns whether it should report its room.
fn take_credits(needed: u32) -> bool {
    let _guard = IrqGuard::new();
    loop {
        let left = CREDITS.with(|c| {
            let left = c.checked_sub(needed)?;
            *c = left;
            Some(left)
        });
        if let Some(left) = left {
            return left < SOUND_CREDIT_UPDATE_THRESHOLD;
        }
        CREDIT_WAITERS.block(0);
    }
}

fn issue(kind: SoundCmdType, imm: u32, args: &[u32]) {
    let update = take_credits(1 + args.len() as u32);
    let message = SoundCmd::new(kind, update, imm).0;
    if args.is_empty() {
        pxi::send(Channel::Sound, message);
    } else {
        pxi::send_with_data(Channel::Sound, message as u16, args);
    }
}

/// Waits for the server on the ARM7 and switches the sound hardware on. Call this before anything
/// else here.
#[doc(alias = "soundInit")]
pub fn init() {
    let mut initialized = INITIALIZED.lock();
    if *initialized {
        return;
    }
    CREDITS.with(|c| *c = SOUND_NUM_CREDITS);
    pxi::set_handler(Channel::Sound, Some(&on_event));
    pxi::wait_remote(Channel::Sound);
    set_power(true);
    *initialized = true;
}

/// Waits until the ARM7 has run all commands, and updates the state of the channels.
#[doc(alias = "soundSynchronize")]
pub fn synchronize() {
    let update = take_credits(1);
    let message = SoundCmd::new(SoundCmdType::Synchronize, update, 0).0;
    pxi::send_and_receive(Channel::Sound, message);
}

/// Switches the sound hardware on or off.
#[doc(alias("soundSetPower", "soundPowerOn", "soundPowerOff"))]
pub fn set_power(enable: bool) {
    issue(SoundCmdType::SetPower, enable.into(), &[]);
}

/// Lets the ARM7 update the state of the channels [`SOUND_UPDATE_HZ`] times per second. This is
/// off by default, because it costs time.
#[doc(alias = "soundSetAutoUpdate")]
pub fn set_auto_update(enable: bool) {
    if AUTO_UPDATE.with(|a| core::mem::replace(a, enable)) != enable {
        issue(SoundCmdType::SetAutoUpdate, enable.into(), &[]);
    }
}

/// Mask of the channels that play. This calls [`synchronize`] unless auto-update is on.
#[doc(alias = "soundGetActiveChannels")]
pub fn active_channels() -> u16 {
    if !AUTO_UPDATE.with(|a| *a) {
        synchronize();
    }
    shared_field!(TRANSFER, sound_active_ch_mask).read()
}

/// Sets the main volume, 0 to 127.
#[doc(alias = "soundSetMixerVolume")]
pub fn set_mixer_volume(volume: u32) {
    issue(SoundCmdType::SetMixerVolume, volume, &[]);
}

/// Sets what both speakers play, and whether to mute the output channels of the capture units.
#[doc(alias("soundSetMixerConfig", "soundSetMixerConfigDirect"))]
pub fn set_mixer_config(left: SoundOutSrc, right: SoundOutSrc, mute_ch1: bool, mute_ch3: bool) {
    let config = sound_mixer_config(left, right, mute_ch1, mute_ch3);
    issue(SoundCmdType::SetMixerConfig, config, &[]);
}

/// Chooses whether the mixer is off in sleep mode, which it is by default.
///
/// The channels start over after that. Without it, they continue where they were, and the console
/// uses more power.
#[doc(alias = "soundSetMixerSleep")]
pub fn set_mixer_sleep(enable: bool) {
    issue(SoundCmdType::SetMixerSleep, enable.into(), &[]);
}

/// Prepares a channel for samples, and starts it if `start` is set.
///
/// The volume goes up to 2047, the pan from 0 (left) to 127. [`sound_timer_from_hz`] calculates
/// the timer.
#[doc(alias = "soundPreparePcm")]
pub fn prepare_pcm(ch: u32, start: bool, volume: u32, pan: u32, timer: u16, pcm: &Pcm) {
    assert!(ch < SOUND_NUM_CHANNELS);
    let (vol, vol_div) = sound_split_volume(volume);
    let args = PreparePcm {
        sad: (pcm.samples.addr - MM_MAINRAM) / 4,
        mode: pcm.mode as u32,
        vol,
        start,
        timer,
        pnt: pcm.loop_start,
        len: pcm.loop_words(),
        vol_div: vol_div as u32,
        fmt: pcm.fmt as u32,
        ch,
    };
    issue(SoundCmdType::PreparePcm, pan & 0x7f, &args.encode());
}

fn psg_index(ch: u32) -> u32 {
    assert!((FIRST_PSG_CHANNEL..SOUND_NUM_CHANNELS).contains(&ch), "not a PSG channel");
    ch - FIRST_PSG_CHANNEL
}

/// Prepares a channel from [`FIRST_PSG_CHANNEL`] on for a square wave, or for noise with the last
/// two.
///
/// A wave has 8 samples, so use `sound_timer_from_hz(8 * frequency)`.
#[doc(alias = "soundPreparePsg")]
pub fn prepare_psg(ch: u32, start: bool, volume: u32, pan: u32, timer: u16, duty: SoundDuty) {
    let (vol, vol_div) = sound_split_volume(volume);
    let args = PreparePsg {
        timer,
        vol,
        vol_div: vol_div as u32,
        duty: duty as u32,
        ch: psg_index(ch),
        start,
    };
    issue(SoundCmdType::PreparePsg, pan & 0x7f, &[args.encode()]);
}

/// Prepares a capture unit.
///
/// Unit 0 records the left side or channel 0, and channel 1 plays its buffer. Unit 1 records the
/// right side or channel 2, and channel 3 plays its buffer. The timer of the playing channel sets
/// the rate.
#[doc(alias("soundPrepareCap", "soundPrepareCapDirect"))]
pub fn prepare_capture(
    unit: u32,
    dst: SoundCapDst,
    src: SoundCapSrc,
    repeat: bool,
    fmt: SoundCapFmt,
    buffer: InputBuffer,
) {
    assert!(unit < SOUND_NUM_CAPTURES);
    let imm = sound_capture(unit, sound_capture_config(dst, src, repeat, fmt));
    issue(SoundCmdType::PrepareCap, imm, &[buffer.addr(), buffer.words()]);
}

/// Starts the channels and capture units in the masks at the same time.
#[doc(alias = "soundStart")]
pub fn start(channels: u16, captures: u32) {
    issue(SoundCmdType::Start, sound_masks(channels, captures), &[]);
}

#[doc(alias = "soundStop")]
pub fn stop(channels: u16, captures: u32) {
    issue(SoundCmdType::Stop, sound_masks(channels, captures), &[]);
}

/// Sets the volume of a channel, 0 to 2047.
#[doc(alias = "soundChSetVolume")]
pub fn set_volume(ch: u32, volume: u32) {
    let (vol, vol_div) = sound_split_volume(volume);
    issue(SoundCmdType::SetVolume, sound_volume(ch, vol, vol_div as u32), &[]);
}

/// Sets the position of a channel, 0 (left) to 127.
#[doc(alias = "soundChSetPan")]
pub fn set_pan(ch: u32, pan: u32) {
    issue(SoundCmdType::SetPan, sound_pan(ch, pan), &[]);
}

/// Sets the rate of a channel, see [`sound_timer_from_hz`].
#[doc(alias = "soundChSetTimer")]
pub fn set_timer(ch: u32, timer: u16) {
    issue(SoundCmdType::SetTimer, sound_timer(ch, timer), &[]);
}

/// Sets the shape of a square wave.
#[doc(alias = "soundChSetDuty")]
pub fn set_duty(ch: u32, duty: SoundDuty) {
    issue(SoundCmdType::SetDuty, sound_duty(psg_index(ch), duty as u32), &[]);
}
