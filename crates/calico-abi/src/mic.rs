// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

crate::c_enum! {
    pub enum MicFmt {
        /// Signed 8-bit PCM
        Pcm8 = 0,
        /// Signed 16-bit PCM
        Pcm16 = 1,
    }
}

crate::c_enum! {
    pub enum MicMode {
        /// Records a single audio buffer, and stops afterwards
        OneShot = 0,
        /// Records a single audio buffer continuously
        Repeat = 1,
        /// Records audio to two alternating and consecutive buffers
        DoubleBuffer = 2,
    }
}

crate::c_enum! {
    pub enum MicRate {
        /// Sampling frequency is equal to sound mixer output (typically 32728 Hz, see `SOUND_MIXER_FREQ_HZ`)
        Full = 0,
        /// Sampling frequency is 1/2 of sound mixer output (typically 16364 Hz)
        Div2 = 1,
        /// Sampling frequency is 1/3 of sound mixer output (typically 10909 Hz)
        Div3 = 2,
        /// Sampling frequency is 1/4 of sound mixer output (typically 8182 Hz)
        Div4 = 3,
    }
}

pub const MICEX_CNT_NO_L: u32 = 1 << 0;

pub const MICEX_CNT_NO_R: u32 = 1 << 1;

#[doc(alias = "MICEX_CNT_RATE_DIV")]
pub const fn micex_cnt_rate_div(x: u32) -> u32 {
    (x & 3) << 2
}

pub const MICEX_CNT_FIFO_EMPTY: u32 = 1 << 8;

pub const MICEX_CNT_FIFO_HALF: u32 = 1 << 9;

pub const MICEX_CNT_FIFO_FULL: u32 = 1 << 10;

pub const MICEX_CNT_FIFO_BORKED: u32 = 1 << 11;

pub const MICEX_CNT_CLEAR_FIFO: u32 = 1 << 12;

pub const MICEX_CNT_IE_FIFO_HALF: u32 = 1 << 13;

pub const MICEX_CNT_IE_FIFO_FULL: u32 = 1 << 14;

pub const MICEX_CNT_ENABLE: u32 = 1 << 15;

/// Sound channel timer that plays back a recording at the right speed.
#[doc(alias = "soundTimerFromMicRate")]
pub const fn sound_timer_from_mic_rate(rate: MicRate) -> u32 {
    512 * (rate as u32 + 1)
}
