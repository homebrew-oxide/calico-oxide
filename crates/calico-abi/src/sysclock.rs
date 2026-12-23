// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

/// Bus clock in Hz: approximately 33.51 MHz on the DS, and exactly 2^24 Hz when the crate is built
/// for the GBA.
pub const SYSTEM_CLOCK: u32 = if cfg!(calico_gba) { 0x1000000 } else { 0x1FF61FE };
