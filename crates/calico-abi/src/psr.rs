// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

/// User execution mode
pub const ARM_PSR_MODE_USR: u32 = 0x10;

/// FIQ execution mode
pub const ARM_PSR_MODE_FIQ: u32 = 0x11;

/// IRQ execution mode
pub const ARM_PSR_MODE_IRQ: u32 = 0x12;

/// Supervisor execution mode
pub const ARM_PSR_MODE_SVC: u32 = 0x13;

/// Data/prefetch abort execution mode
pub const ARM_PSR_MODE_ABT: u32 = 0x17;

/// Undefined instruction execution mode
pub const ARM_PSR_MODE_UND: u32 = 0x1b;

/// System execution mode
pub const ARM_PSR_MODE_SYS: u32 = 0x1f;

/// Execution mode mask
pub const ARM_PSR_MODE_MASK: u32 = 0x1f;

/// THUMB execution mode flag
pub const ARM_PSR_T: u32 = 1 << 5;

/// FIQ masked flag
pub const ARM_PSR_F: u32 = 1 << 6;

/// IRQ masked flag
pub const ARM_PSR_I: u32 = 1 << 7;

/// Q (saturated) condition flag
pub const ARM_PSR_Q: u32 = 1 << 27;

/// V (signed overflow) condition flag
pub const ARM_PSR_V: u32 = 1 << 28;

/// C (carry/unsigned overflow) condition flag
pub const ARM_PSR_C: u32 = 1 << 29;

/// Z (zero) condition flag
pub const ARM_PSR_Z: u32 = 1 << 30;

/// N (negative) condition flag
pub const ARM_PSR_N: u32 = 1 << 31;
