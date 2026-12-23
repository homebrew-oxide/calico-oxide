// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

pub const ARM_ICACHE_SZ: u32 = 0x2000;

pub const ARM_DCACHE_LOG2: u32 = 12;

pub const ARM_DCACHE_SZ: u32 = 0x1000;

pub const ARM_CACHE_LINE_LOG2: u32 = 5;

pub const ARM_CACHE_LINE_SZ: u32 = 32;

pub const ARM_DCACHE_WAYS_LOG2: u32 = 2;

pub const ARM_DCACHE_WAYS: u32 = 4;

pub const ARM_DCACHE_NUM_INDEX_BITS: u32 =
    ARM_DCACHE_LOG2 - ARM_DCACHE_WAYS_LOG2 - ARM_CACHE_LINE_LOG2;

pub const ARM_DCACHE_NUM_TAG_BITS: u32 = 32 - ARM_DCACHE_NUM_INDEX_BITS - ARM_CACHE_LINE_LOG2;

/// Enable the protection unit
pub const CP15_CR_PU_ENABLE: u32 = 1 << 0;

/// Enable data cache
pub const CP15_CR_DCACHE_ENABLE: u32 = 1 << 2;

/// Reserved bits, should be one
pub const CP15_CR_SB1: u32 = 0xF << 3;

/// Use big-endian byte order for all memory fetches
pub const CP15_CR_BIG_ENDIAN: u32 = 1 << 7;

/// Enable instruction cache
pub const CP15_CR_ICACHE_ENABLE: u32 = 1 << 12;

/// If set, exceptions vectors are located at 0xFFFF0000, otherwise at 0x00000000
pub const CP15_CR_ALT_VECTORS: u32 = 1 << 13;

/// If set, use a round-robin cache replacement algo, otherwise it is pseudo-random
pub const CP15_CR_ROUND_ROBIN: u32 = 1 << 14;

/// If set, prevents instruction that load PC from changing THUMB state
pub const CP15_CR_DISABLE_TBIT: u32 = 1 << 15;

/// Enable data TCM
pub const CP15_CR_DTCM_ENABLE: u32 = 1 << 16;

/// Put the data TCM in load mode
pub const CP15_CR_DTCM_LOAD: u32 = 1 << 17;

/// Enable instruction TCM
pub const CP15_CR_ITCM_ENABLE: u32 = 1 << 18;

/// Put the instruction TCM in load mode
pub const CP15_CR_ITCM_LOAD: u32 = 1 << 19;

/// 4 KiB TCM size
pub const CP15_TCM_4K: u32 = 0b00011 << 1;

/// 8 KiB TCM size
pub const CP15_TCM_8K: u32 = 0b00100 << 1;

/// 16 KiB TCM size
pub const CP15_TCM_16K: u32 = 0b00101 << 1;

/// 32 KiB TCM size
pub const CP15_TCM_32K: u32 = 0b00110 << 1;

/// 64 KiB TCM size
pub const CP15_TCM_64K: u32 = 0b00111 << 1;

/// 128 KiB TCM size
pub const CP15_TCM_128K: u32 = 0b01000 << 1;

/// 256 KiB TCM size
pub const CP15_TCM_256K: u32 = 0b01001 << 1;

/// 512 KiB TCM size
pub const CP15_TCM_512K: u32 = 0b01010 << 1;

/// 1 MiB TCM size
pub const CP15_TCM_1M: u32 = 0b01011 << 1;

/// 2 MiB TCM size
pub const CP15_TCM_2M: u32 = 0b01100 << 1;

/// 4 MiB TCM size
pub const CP15_TCM_4M: u32 = 0b01101 << 1;

/// 8 MiB TCM size
pub const CP15_TCM_8M: u32 = 0b01110 << 1;

/// 16 MiB TCM size
pub const CP15_TCM_16M: u32 = 0b01111 << 1;

/// 32 MiB TCM size
pub const CP15_TCM_32M: u32 = 0b10000 << 1;

/// 64 MiB TCM size
pub const CP15_TCM_64M: u32 = 0b10001 << 1;

/// 128 MiB TCM size
pub const CP15_TCM_128M: u32 = 0b10010 << 1;

/// 256 MiB TCM size
pub const CP15_TCM_256M: u32 = 0b10011 << 1;

/// Enable memory region entry
pub const CP15_PU_ENABLE: u32 = 1;

/// 4 KiB memory region
pub const CP15_PU_4K: u32 = 0b01011 << 1;

/// 8 KiB memory region
pub const CP15_PU_8K: u32 = 0b01100 << 1;

/// 16 KiB memory region
pub const CP15_PU_16K: u32 = 0b01101 << 1;

/// 32 KiB memory region
pub const CP15_PU_32K: u32 = 0b01110 << 1;

/// 64 KiB memory region
pub const CP15_PU_64K: u32 = 0b01111 << 1;

/// 128 KiB memory region
pub const CP15_PU_128K: u32 = 0b10000 << 1;

/// 256 KiB memory region
pub const CP15_PU_256K: u32 = 0b10001 << 1;

/// 512 KiB memory region
pub const CP15_PU_512K: u32 = 0b10010 << 1;

/// 1 MiB memory region
pub const CP15_PU_1M: u32 = 0b10011 << 1;

/// 2 MiB memory region
pub const CP15_PU_2M: u32 = 0b10100 << 1;

/// 4 MiB memory region
pub const CP15_PU_4M: u32 = 0b10101 << 1;

/// 8 MiB memory region
pub const CP15_PU_8M: u32 = 0b10110 << 1;

/// 16 MiB memory region
pub const CP15_PU_16M: u32 = 0b10111 << 1;

/// 32 MiB memory region
pub const CP15_PU_32M: u32 = 0b11000 << 1;

/// 64 MiB memory region
pub const CP15_PU_64M: u32 = 0b11001 << 1;

/// 128 MiB memory region
pub const CP15_PU_128M: u32 = 0b11010 << 1;

/// 256 MiB memory region
pub const CP15_PU_256M: u32 = 0b11011 << 1;

/// 512 MiB memory region
pub const CP15_PU_512M: u32 = 0b11100 << 1;

/// 1 GiB memory region
pub const CP15_PU_1G: u32 = 0b11101 << 1;

/// 2 GiB memory region
pub const CP15_PU_2G: u32 = 0b11110 << 1;

/// 4 GiB memory region
pub const CP15_PU_4G: u32 = 0b11111 << 1;

/// PRIV=-- USR=-- memory region permissions
pub const CP15_PU_PERM_NONE: u32 = 0;

/// PRIV=RW USR=-- memory region permissions
pub const CP15_PU_PERM_PRIV_RW: u32 = 1;

/// PRIV=RW USR=R- memory region permissions
pub const CP15_PU_PERM_RW_R: u32 = 2;

/// PRIV=RW USR=RW memory region permissions
pub const CP15_PU_PERM_RW: u32 = 3;

/// PRIV=R- USR=-- memory region permissions
pub const CP15_PU_PERM_PRIV_RO: u32 = 5;

/// PRIV=R- USR=R- memory region permissions
pub const CP15_PU_PERM_RO: u32 = 6;
