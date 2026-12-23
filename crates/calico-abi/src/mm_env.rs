// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

pub const MM_ENV_TWL_AUTOLOAD_PARAM: u32 = 0x2000000;

pub const MM_ENV_TWL_AUTOLOAD: u32 = 0x2000300;

pub const MM_ENV_TWL_USER_SETTINGS: u32 = 0x2000400;

pub const MM_ENV_TWL_WLFIRM_INFO: u32 = 0x20005e0;

pub const MM_ENV_TWL_HWINFO_N: u32 = 0x2000600;

pub const MM_ENV_TWL_AUTOLOAD_EXT: u32 = 0x2000800;

pub const MM_ENV_TWL_SETTINGS_EXT: u32 = 0x2000c00;

pub const MM_ENV_TWL_FREE_1000: u32 = 0x2001000;

/// Size of `MM_ENV_TWL_FREE_1000` (12kb)
pub const MM_ENV_TWL_FREE_1000_SZ: u32 = 0x3000;

pub const MM_ENV_TWL_APP_START: u32 = 0x2004000;

pub const MM_ENV_HB_BOOTSTUB: u32 = 0x2ff4000;

/// Size of `MM_ENV_HB_BOOTSTUB` (32kb)
pub const MM_ENV_HB_BOOTSTUB_SZ: u32 = 0x8000;

pub const MM_ENV_CARD_TWL_HEADER: u32 = 0x2ffc000;

pub const MM_ENV_FREE_D000: u32 = 0x2ffd000;

/// Size of `MM_ENV_FREE_D000`
pub const MM_ENV_FREE_D000_SZ: u32 = 0x7b0;

pub const MM_ENV_TWL_VERSION_INFO: u32 = 0x2ffd7b0;

pub const MM_ENV_TWL_NAND_INFO: u32 = 0x2ffd7bc;

pub const MM_ENV_TWL_TITLE_LIST: u32 = 0x2ffd800;

pub const MM_ENV_TWL_DEVICE_LIST: u32 = 0x2ffdc00;

pub const MM_ENV_APP_TWL_HEADER: u32 = 0x2ffe000;

pub const MM_ENV_FREE_F000: u32 = 0x2fff000;

/// Size of `MM_ENV_FREE_F000` (2.625kb)
pub const MM_ENV_FREE_F000_SZ: u32 = 0xa80;

pub const MM_ENV_CARD_NDS_HEADER: u32 = 0x2fffa80;

pub const MM_ENV_BOOT_PARAM_EX: u32 = 0x2fffbe0;

/// Size of `MM_ENV_BOOT_PARAM_EX_SZ`
pub const MM_ENV_BOOT_PARAM_EX_SZ: u32 = 0x20;

pub const MM_ENV_FW_BOOT_INFO: u32 = 0x2fffc00;

pub const MM_ENV_BOOT_PARAM: u32 = 0x2fffc40;

/// Size of `MM_ENV_BOOT_PARAM`
pub const MM_ENV_BOOT_PARAM_SZ: u32 = 0x40;

pub const MM_ENV_USER_SETTINGS: u32 = 0x2fffc80;

pub const MM_ENV_FREE_FCF0: u32 = 0x2fffcf0;

/// Size of `MM_ENV_FREE_FCF0`
pub const MM_ENV_FREE_FCF0_SZ: u32 = 0x78;

pub const MM_ENV_TWL_HWINFO_S: u32 = 0x2fffd68;

/// Bottom of ARM9 exception stack
pub const MM_ENV_EXCPT_STACK_BOTTOM: u32 = 0x2fffd80;

/// Top of ARM9 exception stack
pub const MM_ENV_EXCPT_STACK_TOP: u32 = 0x2fffd9c;

/// Pointer to ARM9 exception handling routine
pub const MM_ENV_EXCPT_VECTOR: u32 = MM_ENV_EXCPT_STACK_TOP;

pub const MM_ENV_FREE_FDA0: u32 = 0x2fffda0;

/// Size of `MM_ENV_FREE_FDA0`
pub const MM_ENV_FREE_FDA0_SZ: u32 = 0x50;

pub const MM_ENV_TWL_SCFG_BACKUP: u32 = 0x2fffdf0;

pub const MM_ENV_TWL_RESET_FLAGS: u32 = 0x2fffdfa;

pub const MM_ENV_TWL_SETTINGS_PTR: u32 = 0x2fffdfc;

pub const MM_ENV_APP_NDS_HEADER: u32 = 0x2fffe00;

pub const MM_ENV_ARGV_HEADER: u32 = 0x2fffe70;

pub const MM_ENV_FREE_FF60: u32 = 0x2ffff60;

/// Size of `MM_ENV_FREE_FF60`
pub const MM_ENV_FREE_FF60_SZ: u32 = 0x9c;

pub const MM_ENV_MAIN_MEM_CMD: u32 = 0x2fffffe;
