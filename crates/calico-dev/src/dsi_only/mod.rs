// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! What ARM7 programs only need in DSi mode.
//!
//! The linker script `ds7.ld` finds this code by the name of the module, and puts it into memory
//! that DS consoles do not have. Types that other code formats or drops belong elsewhere.

pub mod aes;
pub mod ar6k;
pub mod sdio;
pub mod sdmmc;
pub mod sha1;
pub mod wpa;
