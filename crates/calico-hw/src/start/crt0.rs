// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Routines that the startup code of both processors uses.

use calico_abi::{io::*, mm::MM_IO, ndma::*};
use core::arch::global_asm;

const NDMA_G_CONFIG: u32 =
    NDMA_G_ROUND_ROBIN | ndma_g_rr_cycles(if cfg!(target_feature = "v5te") { 32 } else { 16 });

global_asm!(
    ".section .crt0.common, \"ax\", %progbits",
    ".arm",
    ".balign 4",
    // Stops DMA channels and timers. r4 = DSi mode, clobbers r0-r2.
    ".global __calico_crt0_quiesce",
    ".type __calico_crt0_quiesce, %function",
    "__calico_crt0_quiesce:",
    "mov r0, #0",
    "mov r1, #{io}",
    "strh r0, [r1, #{dma0}]",
    "strh r0, [r1, #{dma1}]",
    "strh r0, [r1, #{dma2}]",
    "strh r0, [r1, #{dma3}]",
    "add r1, r1, #{timers}",
    "strh r0, [r1, #2]",
    "strh r0, [r1, #6]",
    "strh r0, [r1, #10]",
    "strh r0, [r1, #14]",
    "cmp r4, #0",
    "bxeq lr",
    "ldr r1, ={ndma}",
    "ldr r2, ={ndma_config}",
    "str r2, [r1]",
    "str r0, [r1, #0x1c]",
    "str r0, [r1, #0x38]",
    "str r0, [r1, #0x54]",
    "str r0, [r1, #0x70]",
    "bx lr",
    ".pool",
    // Copies the sections of the load list at r0 into place and clears what follows them.
    ".global __calico_crt0_load",
    ".type __calico_crt0_load, %function",
    "__calico_crt0_load:",
    "push {{r4-r9, lr}}",
    "ldm r0, {{r4-r6}}",
    ".Lcrt0_next_section:",
    "cmp r5, r6",
    "popeq {{r4-r9, lr}}",
    "bxeq lr",
    "ldm r5!, {{r7-r9}}",
    ".Lcrt0_copy:",
    "cmp r7, r8",
    "ldrlo r0, [r4], #4",
    "strlo r0, [r7], #4",
    "blo .Lcrt0_copy",
    "mov r0, #0",
    ".Lcrt0_clear:",
    "cmp r7, r9",
    "strlo r0, [r7], #4",
    "blo .Lcrt0_clear",
    "b .Lcrt0_next_section",
    io = const MM_IO,
    dma0 = const io_dmaxcnt(0) + 2,
    dma1 = const io_dmaxcnt(1) + 2,
    dma2 = const io_dmaxcnt(2) + 2,
    dma3 = const io_dmaxcnt(3) + 2,
    timers = const io_tmxcnt(0),
    ndma = const MM_IO + IO_NDMAGCNT,
    ndma_config = const NDMA_G_CONFIG,
);
const _: () = assert!(io_ndmaxcnt(0) == IO_NDMAGCNT + 0x1c && io_ndmaxcnt(3) == IO_NDMAGCNT + 0x70);
