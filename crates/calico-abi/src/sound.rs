// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
#[allow(unused_imports)]
use crate::sysclock::*;

pub const SOUND_CLOCK: u32 = SYSTEM_CLOCK / 2;

pub const SOUND_MIXER_FREQ_HZ: u32 = SYSTEM_CLOCK / 1024;

pub const SOUND_UPDATE_HZ: u32 = 192;

pub const SOUND_NUM_CHANNELS: u32 = 16;

pub const SOUND_NUM_CAPTURES: u32 = 2;

crate::c_enum! {
    pub enum SoundOutSrc {
        /// Left/right mixer output
        Mixer = 0,
        /// Sound mixer channel 1 (i.e. output channel of capture unit 0)
        Ch1 = 1,
        /// Sound mixer channel 3 (i.e. output channel of capture unit 1)
        Ch3 = 2,
        /// Addition of sound mixer channels 1 and 3
        Ch1Ch3 = 3,
    }
}

crate::c_enum! {
    pub enum SoundVolDiv {
        Div1 = 0,
        Div2 = 1,
        Div4 = 2,
        Div16 = 3,
    }
}

crate::c_enum! {
    pub enum SoundMode {
        /// Plays back sample data without any automatic looping/length control
        Manual = 0,
        /// Loops the sample using the specified loop point and length, until the channel is manually stopped
        Repeat = 1,
        /// Plays back the sample once using the specified length, and afterwards stops the channel
        OneShot = 2,
    }
}

crate::c_enum! {
    pub enum SoundFmt {
        /// Signed 8-bit PCM
        Pcm8 = 0,
        /// Signed 16-bit PCM
        Pcm16 = 1,
        /// IMA-ADPCM (4-bit)
        ImaAdpcm = 2,
        /// Special value used by PSG-compatible sound channels
        Psg = 3,
    }
}

crate::c_enum! {
    pub enum SoundDuty {
        /// 12.5% high, 87.5% low (`_-------`)
        Percent12_5 = 0,
        /// 25%   high, 75%   low (`__------`)
        Percent25 = 1,
        /// 37.5% high, 62.5% low (`___-----`)
        Percent37_5 = 2,
        /// 50%   high, 50%   low (`____----`)
        Percent50 = 3,
        /// 62.5% high, 37.5% low (`_____---`)
        Percent62_5 = 4,
        /// 75%   high, 25%   low (`______--`)
        Percent75 = 5,
        /// 87.5% high, 12.5% low (`_______-`)
        Percent87_5 = 6,
        /// 0%    high, 100%  low (`________`)
        Percent0 = 7,
    }
}

crate::c_enum! {
    pub enum SoundCapDst {
        /// Outputs the output channel normally
        ChBNormal = 0,
        /// Adds the output channel to the input channel
        ChBAddToA = 1,
    }
}
#[allow(non_upper_case_globals)]
impl SoundCapDst {
    /// (Unit 0) Outputs mixer channel 1 normally
    pub const Ch1Normal: Self = Self::ChBNormal;
    /// (Unit 0) Adds mixer channel 1 to channel 0
    pub const Ch1AddTo0: Self = Self::ChBAddToA;
    /// (Unit 1) Outputs mixer channel 3 normally
    pub const Ch3Normal: Self = Self::ChBNormal;
    /// (Unit 1) Adds mixer channel 3 to channel 2
    pub const Ch3AddTo2: Self = Self::ChBAddToA;
}

crate::c_enum! {
    pub enum SoundCapSrc {
        /// Captures audio from the left/right mixer output
        Mixer = 0,
        /// Captures audio from the associated input channel
        ChA = 1,
    }
}
#[allow(non_upper_case_globals)]
impl SoundCapSrc {
    /// (Unit 0) Captures audio from the left mixer output
    pub const LeftMixer: Self = Self::Mixer;
    /// (Unit 0) Captures audio from mixer channel 0
    pub const Ch0: Self = Self::ChA;
    /// (Unit 1) Captures audio from the right mixer output
    pub const RightMixer: Self = Self::Mixer;
    /// (Unit 1) Captures audio from mixer channel 2
    pub const Ch2: Self = Self::ChA;
}

crate::c_enum! {
    pub enum SoundCapFmt {
        /// Signed 16-bit PCM
        Pcm16 = 0,
        /// Signed 8-bit PCM
        Pcm8 = 1,
    }
}

#[doc(alias = "SOUNDCNT_VOL")]
pub const fn soundcnt_vol(x: u32) -> u32 {
    x & 0x7f
}

#[doc(alias = "SOUNDCNT_MIXER_CFG")]
pub const fn soundcnt_mixer_cfg(x: u32) -> u32 {
    (x & 0x3f) << 8
}

#[doc(alias = "SOUNDCNT_OUT_SRC_L")]
pub const fn soundcnt_out_src_l(x: u32) -> u32 {
    (x & 3) << 8
}

#[doc(alias = "SOUNDCNT_OUT_SRC_R")]
pub const fn soundcnt_out_src_r(x: u32) -> u32 {
    (x & 3) << 10
}

pub const SOUNDCNT_MUTE_CH1: u32 = 1 << 12;

pub const SOUNDCNT_MUTE_CH3: u32 = 1 << 13;

pub const SOUNDCNT_ENABLE: u32 = 1 << 15;

/// 0..8
#[doc(alias = "SNDEXCNT_MIX_RATIO")]
pub const fn sndexcnt_mix_ratio(x: u32) -> u32 {
    x & 0xf
}

/// SYSTEM_CLOCK/1024
pub const SNDEXCNT_I2S_32728_HZ: u32 = 0 << 13;

/// ???????
pub const SNDEXCNT_I2S_4761x_HZ: u32 = 1 << 13;

pub const SNDEXCNT_MUTE: u32 = 1 << 14;

pub const SNDEXCNT_ENABLE: u32 = 1 << 15;

#[doc(alias = "SOUNDxCNT_VOL")]
pub const fn soundxcnt_vol(x: u32) -> u32 {
    x & 0x7f
}

#[doc(alias = "SOUNDxCNT_VOL_DIV")]
pub const fn soundxcnt_vol_div(x: u32) -> u32 {
    (x & 3) << 8
}

pub const SOUNDxCNT_HOLD: u32 = 1 << 15;

#[doc(alias = "SOUNDxCNT_PAN")]
pub const fn soundxcnt_pan(x: u32) -> u32 {
    (x & 0x7f) << 16
}

#[doc(alias = "SOUNDxCNT_DUTY")]
pub const fn soundxcnt_duty(x: u32) -> u32 {
    (x & 7) << 24
}

#[doc(alias = "SOUNDxCNT_MODE")]
pub const fn soundxcnt_mode(x: u32) -> u32 {
    (x & 3) << 27
}

#[doc(alias = "SOUNDxCNT_FMT")]
pub const fn soundxcnt_fmt(x: u32) -> u32 {
    (x & 3) << 29
}

pub const SOUNDxCNT_ENABLE: u32 = 1 << 31;

#[doc(alias = "SNDCAPxCNT_CFG")]
pub const fn sndcapxcnt_cfg(x: u32) -> u32 {
    x & 0xf
}

#[doc(alias = "SNDCAPxCNT_DST")]
pub const fn sndcapxcnt_dst(x: u32) -> u32 {
    x & 1
}

#[doc(alias = "SNDCAPxCNT_SRC")]
pub const fn sndcapxcnt_src(x: u32) -> u32 {
    (x & 1) << 1
}

pub const SNDCAPxCNT_LOOP: u32 = 1 << 2;

pub const SNDCAPxCNT_ONESHOT: u32 = 1 << 2;

#[doc(alias = "SNDCAPxCNT_FMT")]
pub const fn sndcapxcnt_fmt(x: u32) -> u32 {
    (x & 1) << 3
}

pub const SNDCAPxCNT_ENABLE: u32 = 1 << 7;

/// Or this to a channel number of the C interface to start the channel at once. The functions here
/// take a flag instead.
pub const SOUND_START: u32 = 1 << 4;

/// Channel timer for a sampling rate in Hz.
#[doc(alias = "soundTimerFromHz")]
pub const fn sound_timer_from_hz(hz: u32) -> u32 {
    (SOUND_CLOCK + hz / 2) / hz
}

/// Mixer setting: the sources of both sides, and whether to mute channels 1 and 3.
#[doc(alias = "soundMakeMixerConfig")]
pub const fn sound_mixer_config(
    left: SoundOutSrc,
    right: SoundOutSrc,
    mute_ch1: bool,
    mute_ch3: bool,
) -> u32 {
    left as u32 | (right as u32) << 2 | (mute_ch1 as u32) << 4 | (mute_ch3 as u32) << 5
}

/// Setting of a capture unit.
#[doc(alias = "soundMakeCapConfig")]
pub const fn sound_capture_config(
    dst: SoundCapDst,
    src: SoundCapSrc,
    repeat: bool,
    fmt: SoundCapFmt,
) -> u32 {
    dst as u32 | (src as u32) << 1 | (!repeat as u32) << 2 | (fmt as u32) << 3
}

/// `SNDCAPxCNT_ENABLE` bits of both capture units for a mask of units.
#[doc(alias = "soundExpandCapMask")]
pub const fn sound_expand_capture_mask(units: u32) -> u16 {
    let enable = SNDCAPxCNT_ENABLE as u16;
    ((units & 1) as u16 * enable) | ((units >> 1 & 1) as u16 * (enable << 8))
}

/// Splits an 11-bit volume (0 to 2047) into the volume and divider of a channel.
pub const fn sound_split_volume(volume: u32) -> (u32, SoundVolDiv) {
    match volume {
        0..0x80 => (volume, SoundVolDiv::Div16),
        0x80..0x200 => (volume / 4, SoundVolDiv::Div4),
        0x200..0x400 => (volume / 8, SoundVolDiv::Div2),
        0x400..0x800 => (volume / 16, SoundVolDiv::Div1),
        _ => (0x7f, SoundVolDiv::Div1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert_eq!(sound_timer_from_hz(32728), 512);
        assert_eq!(sound_timer_from_hz(22050), 760);
        let config = sound_mixer_config(SoundOutSrc::Ch1, SoundOutSrc::Ch3, true, false);
        assert_eq!(config, 0b01_1001);
        let config = sound_capture_config(
            SoundCapDst::ChBAddToA,
            SoundCapSrc::ChA,
            false,
            SoundCapFmt::Pcm8,
        );
        assert_eq!(config, 0xf);
        assert_eq!(sound_expand_capture_mask(3), 0x8080);
        assert_eq!(sound_expand_capture_mask(2), 0x8000);
    }

    #[test]
    fn volumes() {
        assert_eq!(sound_split_volume(0x7f), (0x7f, SoundVolDiv::Div16));
        assert_eq!(sound_split_volume(0x80), (0x20, SoundVolDiv::Div4));
        assert_eq!(sound_split_volume(0x3ff), (0x7f, SoundVolDiv::Div2));
        assert_eq!(sound_split_volume(2047), (0x7f, SoundVolDiv::Div1));
        assert_eq!(sound_split_volume(5000), (0x7f, SoundVolDiv::Div1));
    }
}
