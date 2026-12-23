// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Microphone recordings.
//!
//! The ARM7 records for the ARM9. Start the server there, and call `mic::init` on the ARM9. The
//! amplifier has to be on too, see [`pm::set_mic_amp`](crate::pm::set_mic_amp).

pub use calico_abi::mic::{MicFmt, MicMode, MicRate, sound_timer_from_mic_rate};
pub use calico_hw::mem::InputBuffer;

#[cfg(target_feature = "v5te")]
mod arm9;
#[cfg(target_feature = "v5te")]
pub use arm9::*;
#[cfg(not(target_feature = "v5te"))]
mod arm7;
#[cfg(not(target_feature = "v5te"))]
pub use arm7::*;
