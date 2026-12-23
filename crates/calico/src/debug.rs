// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Debug output.
//!
//! [`EmulatorOutput`] reaches emulators. Apart from that, the ARM7 can write to a buffer in main
//! RAM, and a thread of the ARM9 passes that text on.

use calico_hw::regs::REG_EMULATOR_CHAR;
use core::fmt;

/// Target for `write!` that sends text to the log of an emulator. Consoles ignore it.
pub struct EmulatorOutput;

impl fmt::Write for EmulatorOutput {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for byte in s.bytes() {
            REG_EMULATOR_CHAR.write(byte);
        }
        Ok(())
    }
}

#[cfg(not(target_feature = "v5te"))]
pub use arm7::*;
#[cfg(target_feature = "v5te")]
pub use arm9::*;

#[cfg(not(target_feature = "v5te"))]
mod arm7 {
    use crate::{pxi, sync::Mutex};
    use calico_abi::env::*;
    use calico_hw::{mem::DEBUG_BUFFER, shared_field};
    use core::fmt;

    /// When text goes to the ARM9.
    #[doc(alias = "DebugBufferMode")]
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum BufferMode {
        /// At once.
        None = 0,
        /// After each line.
        Line = 1,
        /// When the buffer is full.
        Full = 2,
    }

    static MODE: Mutex<BufferMode> = Mutex::new(BufferMode::Line);

    #[doc(alias("debugSetBufferMode", "g_dbgBufMode"))]
    pub fn set_buffer_mode(mode: BufferMode) {
        *MODE.lock() = mode;
    }

    /// Sends text, and waits until the ARM9 runs `debug::install_arm7_support`.
    #[doc(alias = "debugOutput")]
    pub fn write(mut text: &[u8]) {
        let mode = MODE.lock();
        let flags = shared_field!(DEBUG_BUFFER, flags);
        let size = shared_field!(DEBUG_BUFFER, size);
        while !text.is_empty() {
            while flags.read() & (DBG_BUF_ALIVE | DBG_BUF_BUSY) != DBG_BUF_ALIVE {
                pxi::wait_ping();
            }
            let used = usize::from(size.read());
            let free = size_of::<DebugBuffer>() - 4 - used;
            let mut chunk = &text[..text.len().min(free)];
            let mut flush = *mode == BufferMode::None || chunk.len() == free;
            if *mode == BufferMode::Line
                && let Some(newline) = chunk.iter().position(|&b| b == b'\n')
            {
                chunk = &chunk[..=newline];
                flush = true;
            }
            for (i, byte) in chunk.iter().enumerate() {
                shared_field!(DEBUG_BUFFER, data[used + i]).write(*byte);
            }
            size.write((used + chunk.len()) as u16);
            text = &text[chunk.len()..];
            if flush {
                flags.write(flags.read() | DBG_BUF_BUSY);
                pxi::ping();
            }
        }
    }

    /// Target for `write!` that sends text to the ARM9.
    pub struct DebugOutput;

    impl fmt::Write for DebugOutput {
        fn write_str(&mut self, s: &str) -> fmt::Result {
            write(s.as_bytes());
            Ok(())
        }
    }
}

#[cfg(target_feature = "v5te")]
mod arm9 {
    use crate::{
        pxi,
        thread::{self, SpawnError, Stack},
    };
    use calico_abi::env::*;
    use calico_hw::{mem::DEBUG_BUFFER, shared_field};

    /// Receives a piece of text from the ARM7.
    #[doc(alias = "Arm7DebugFn")]
    pub type Sink = fn(&[u8]);

    /// Starts a thread that passes the text of the ARM7 to `sink`.
    ///
    /// The thread also runs `sink`, so the stack has to be large enough for that.
    #[doc(alias = "installArm7DebugSupport")]
    pub fn install_arm7_support<const N: usize>(
        sink: Sink,
        stack: &'static Stack<N>,
        prio: u8,
    ) -> Result<(), SpawnError> {
        let serve = move || {
            let shared_flags = shared_field!(DEBUG_BUFFER, flags);
            let shared_size = shared_field!(DEBUG_BUFFER, size);
            shared_flags.write(DBG_BUF_ALIVE);
            pxi::ping();
            loop {
                let flags = shared_flags.read();
                if flags & DBG_BUF_BUSY == 0 {
                    pxi::wait_ping();
                    continue;
                }
                let size = usize::from(shared_size.read()).min(size_of::<DebugBuffer>() - 4);
                let mut text = [0; 64];
                for start in (0..size).step_by(text.len()) {
                    let chunk = &mut text[..(size - start).min(64)];
                    for (i, byte) in chunk.iter_mut().enumerate() {
                        *byte = shared_field!(DEBUG_BUFFER, data[start + i]).read();
                    }
                    sink(chunk);
                }
                shared_size.write(0);
                shared_flags.write(flags & !DBG_BUF_BUSY);
                pxi::ping();
            }
        };
        thread::spawn(stack, prio, serve).map(drop)
    }
}
