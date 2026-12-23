// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! AES engine of the DSi.
//!
//! It only does AES-CTR and AES-CCM. The registers for its data are in [`regs`](crate::regs).

use crate::sync::{Mutex, MutexGuard};
use calico_hw::regs::*;

pub use calico_abi::aes::*;

static LOCK: Mutex<()> = Mutex::new(());

/// Reserves the engine for the current thread.
pub struct Engine {
    _guard: MutexGuard<'static, ()>,
}

/// Waits until the engine is free and idle.
pub fn lock() -> Engine {
    let guard = LOCK.lock();
    wait_ready();
    Engine { _guard: guard }
}

/// Waits until the engine is idle.
#[doc(alias = "aesBusyWaitReady")]
pub fn wait_ready() {
    while REG_AES_CNT.read() & (AES_BUSY | AES_KEY_SCHEDULE_BUSY) != 0 {}
}

/// Waits until the engine took all its input.
#[doc(alias = "aesBusyWaitWrFifoReady")]
pub fn wait_write_fifo() {
    while aes_wrfifo_count(REG_AES_CNT.read()) > 0 {}
}

/// Waits until the output FIFO is full.
#[doc(alias = "aesBusyWaitRdFifoReady")]
pub fn wait_read_fifo() {
    while aes_rdfifo_count(REG_AES_CNT.read()) < AES_FIFO_SZ_WORDS {}
}

impl Engine {
    /// Uses the key in a slot from now on.
    #[doc(alias = "aesSelectKeySlot")]
    pub fn select_key_slot(&self, slot: AesKeySlot) {
        REG_AES_CNT.modify(|v| v & !aes_key_slot(3) | aes_key_slot(slot as u32) | AES_KEY_SELECT);
        while REG_AES_CNT.read() & AES_KEY_SCHEDULE_BUSY != 0 {}
    }

    /// Sets the initial counter.
    pub fn set_iv(&self, iv: AesBlock) {
        for (i, word) in iv.0.into_iter().enumerate() {
            aes_iv(i).write(word);
        }
    }

    /// Puts a key into a slot.
    pub fn set_slot_key(&self, slot: AesKeySlot, key: AesBlock) {
        for (i, word) in key.0.into_iter().enumerate() {
            aes_slot_key(slot as usize, i).write(word);
        }
    }

    /// Replaces a word of the second half that the key in a slot is made from.
    pub fn set_slot_y_word(&self, slot: AesKeySlot, index: usize, word: u32) {
        aes_slot_y(slot as usize, index).write(word);
    }
}
