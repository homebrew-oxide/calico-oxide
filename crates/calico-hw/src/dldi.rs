// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Space for a storage driver. Tools replace it in the finished program, and the ARM7 copies the
//! driver to its own memory during startup.

use calico_dev::dldi::*;
use core::arch::global_asm;

global_asm!(
    ".section .dldi, \"ax\", %progbits",
    ".arm",
    ".balign 4",
    ".global __calico_dldi",
    ".type __calico_dldi, %object",
    "__calico_dldi:",
    ".word {magic}",
    ".ascii \" Chishm\\0\"",
    ".byte 1, {size_log2}, 0, {size_log2}",
    "1: .ascii \"Default (No interface)\"",
    ".space {name_len} - (. - 1b)",
    ".word __calico_dldi, .Ldldi_end",
    ".word 0, 0, 0, 0, 0, 0",
    ".ascii \"DLDI\"",
    ".word 0",
    ".word .Ldldi_fail, .Ldldi_fail, .Ldldi_fail, .Ldldi_fail, .Ldldi_fail, .Ldldi_fail",
    ".Ldldi_fail:",
    "mov r0, #0",
    "bx lr",
    ".space {size} - (. - __calico_dldi)",
    ".Ldldi_end:",
    ".size __calico_dldi, . - __calico_dldi",
    magic = const DLDI_MAGIC_VAL,
    size_log2 = const DLDI_SIZE_MAX,
    name_len = const DLDI_FRIENDLY_NAME_LEN,
    size = const DLDI_MAX_ALLOC_SZ,
);

unsafe extern "C" {
    static __calico_dldi: [u8; 0];
}

/// Makes the linker keep the space.
pub fn keep() {
    core::hint::black_box(&raw const __calico_dldi);
}
