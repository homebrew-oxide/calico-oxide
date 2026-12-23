// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Sound channels, mixer and capture units.
//!
//! The hardware belongs to the ARM7. To use it from the ARM9, start the server on the ARM7 and
//! call `sound::init` on the ARM9. Commands are queued there and run asynchronously.

#[cfg(target_feature = "v5te")]
use calico_hw::mem::is_shared;

pub use calico_abi::sound::*;
pub use calico_hw::mem::InputBuffer;

#[cfg(target_feature = "v5te")]
mod arm9;
#[cfg(target_feature = "v5te")]
pub use arm9::*;
#[cfg(not(target_feature = "v5te"))]
mod arm7;
#[cfg(not(target_feature = "v5te"))]
pub use arm7::*;

/// First channel that can play PSG tones. The last two of them make noise.
pub const FIRST_PSG_CHANNEL: u32 = 8;

/// Samples that a channel can play.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Samples {
    addr: u32,
    words: u32,
}

impl Samples {
    /// Uses samples that never move, in the format of the channel. On the ARM9, they have to be in
    /// main RAM.
    pub fn new(data: &'static [u32]) -> Self {
        #[cfg(target_feature = "v5te")]
        {
            assert!(is_shared(data.as_ptr()), "samples have to be in main RAM");
            calico_hw::cache::dcache_flush(data.as_ptr(), size_of_val(data));
        }
        Self { addr: data.as_ptr() as usize as u32, words: data.len() as u32 }
    }

    /// Uses samples in memory that the program manages itself, like the buffers of a stream.
    ///
    /// # Safety
    ///
    /// `addr` has to be aligned to 4 bytes and visible to the ARM7. The `words` words there have
    /// to stay valid until no channel plays them any more. The ARM9 has to flush its data cache.
    #[allow(unsafe_code)]
    pub const unsafe fn from_raw(addr: u32, words: u32) -> Self {
        Self { addr, words }
    }

    /// Part of the samples, in words.
    ///
    /// # Panics
    ///
    /// Panics if the range does not fit.
    pub const fn slice(self, start: u32, words: u32) -> Self {
        assert!(start <= self.words && words <= self.words - start);
        Self { addr: self.addr + start * 4, words }
    }

    pub const fn words(self) -> u32 {
        self.words
    }
}

/// Plays a recording.
impl From<InputBuffer> for Samples {
    fn from(buffer: InputBuffer) -> Self {
        Self { addr: buffer.addr(), words: buffer.words() }
    }
}

/// What a channel plays.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pcm {
    pub samples: Samples,
    pub fmt: SoundFmt,
    pub mode: SoundMode,
    /// Where [`SoundMode::Repeat`] continues after the end, in words.
    pub loop_start: u16,
}

impl Pcm {
    /// Words after the loop start, for the length register.
    fn loop_words(&self) -> u32 {
        assert!(u32::from(self.loop_start) <= self.samples.words, "the loop starts after the end");
        self.samples.words - u32::from(self.loop_start)
    }
}
