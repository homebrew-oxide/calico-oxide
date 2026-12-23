// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Structures that the firmware, the loader and calico keep in shared main RAM or in the ROM.
//!
//! Pointers are stored as 32-bit addresses, so the layouts are the same on every host.

use core::mem::{offset_of, size_of};

pub use crate::env_consts::*;
use crate::mm_env::{MM_ENV_BOOT_PARAM_SZ, MM_ENV_FREE_D000_SZ, MM_ENV_FREE_FF60_SZ};

macro_rules! layout {
    ($ty:ty, $size:expr $(, $field:ident @ $offset:expr)* $(,)?) => {
        const _: () = {
            assert!(size_of::<$ty>() == $size);
            $(assert!(core::mem::offset_of!($ty, $field) == $offset);)*
        };
    };
}
pub(crate) use layout;

/// NDS ROM header.
#[doc(alias = "EnvNdsHeader")]
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct NdsHeader {
    pub title: [u8; 12],
    pub gamecode: [u8; 4],
    pub makercode: [u8; 2],
    pub unitcode: u8,
    pub encryption_seed_select: u8,
    pub device_capacity: u8,
    pub _pad_0x15: [u8; 7],
    pub twl_flags: u8,
    pub ntr_region_flags: u8,
    pub rom_version: u8,
    pub ntr_flags: u8,
    pub arm9_rom_offset: u32,
    pub arm9_entrypoint: u32,
    pub arm9_ram_address: u32,
    pub arm9_size: u32,
    pub arm7_rom_offset: u32,
    pub arm7_entrypoint: u32,
    pub arm7_ram_address: u32,
    pub arm7_size: u32,
    pub fnt_rom_offset: u32,
    pub fnt_size: u32,
    pub fat_rom_offset: u32,
    pub fat_size: u32,
    pub arm9_ovl_rom_offset: u32,
    pub arm9_ovl_size: u32,
    pub arm7_ovl_rom_offset: u32,
    pub arm7_ovl_size: u32,
    pub cardcnt_normal: u32,
    pub cardcnt_key1: u32,
    pub banner_rom_offset: u32,
    pub secure_area_crc16: u16,
    pub secure_area_delay: u16,
    pub arm9_loadlist_hook: u32,
    pub arm7_loadlist_hook: u32,
    pub secure_area_disable_magic: [u32; 2],
    pub ntr_rom_size: u32,
    pub rom_header_size: u32,
    pub arm9_param_rom_offset: u32,
    pub arm7_param_rom_offset: u32,
    pub _uninteresting_0x90: [u32; 0x30 / 4],
    pub nintendo_logo: [u8; 0x9c],
    pub nintendo_logo_crc16: u16,
    pub header_crc16: u16,
}
layout!(NdsHeader, 0x160, arm9_rom_offset @ 0x20, fnt_rom_offset @ 0x40, secure_area_crc16 @ 0x6c,
    ntr_rom_size @ 0x80, nintendo_logo @ 0xc0, header_crc16 @ 0x15e);

#[doc(alias = "EnvNdsHeaderDebugFields")]
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct NdsHeaderDebugFields {
    pub debug_rom_offset: u32,
    pub debug_size: u32,
    pub debug_ram_address: u32,
    pub _pad_0x0c: u32,
}
layout!(NdsHeaderDebugFields, 0x10);

/// NDS ROM header with debug fields.
#[doc(alias = "EnvNdsHeaderDebug")]
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct NdsHeaderDebug {
    pub base: NdsHeader,
    pub debug: NdsHeaderDebugFields,
}
layout!(NdsHeaderDebug, 0x170, debug @ 0x160);

/// DSi ROM header.
#[doc(alias = "EnvTwlHeader")]
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct TwlHeader {
    pub base: NdsHeader,
    pub debug: NdsHeaderDebugFields,
    pub _pad_0x170: [u8; 0x10],
    pub mbk_slot_settings: [u32; 5],
    pub arm9_mbk_map_settings: [u32; 3],
    pub arm7_mbk_map_settings: [u32; 3],
    /// Bits 0-23 hold the slot write protection, bits 24-31 the WRAMCNT value.
    pub mbk_slotwrprot_wramcnt: u32,
    pub twl_region_flags: u32,
    pub twl_access_control: u32,
    pub scfg_ext7_setting: u32,
    pub _pad_0x1bc: [u8; 3],
    pub twl_flags2: u8,
    pub arm9i_rom_offset: u32,
    pub _unused_0x1c4: u32,
    pub arm9i_ram_address: u32,
    pub arm9i_size: u32,
    pub arm7i_rom_offset: u32,
    pub device_list_ram_address: u32,
    pub arm7i_ram_address: u32,
    pub arm7i_size: u32,
    pub ntr_digest_rom_start: u32,
    pub ntr_digest_size: u32,
    pub twl_digest_rom_start: u32,
    pub twl_digest_size: u32,
    pub digest_level1_rom_offset: u32,
    pub digest_level1_size: u32,
    pub digest_level0_rom_offset: u32,
    pub digest_level0_size: u32,
    pub digest_sector_size: u32,
    pub digest_sectors_per_block: u32,
    pub twl_banner_size: u32,
    pub _uninteresting_0x20c: u32,
    pub twl_rom_size: u32,
    pub _uninteresting_0x214: u32,
    pub arm9i_param_rom_offset: u32,
    pub arm7i_param_rom_offset: u32,
    pub arm9_modcrypt_rom_start: u32,
    pub arm9_modcrypt_size: u32,
    pub arm7_modcrypt_rom_start: u32,
    pub arm7_modcrypt_size: u32,
    pub title_id_low: u32,
    pub title_id_high: u32,
    pub public_sav_size: u32,
    pub private_sav_size: u32,
    pub _pad_0x240: [u8; 0xb0],
    pub age_ratings: [u8; 0x10],
    pub hmac_arm9: [u8; 20],
    pub hmac_arm7: [u8; 20],
    pub hmac_digest_level0: [u8; 20],
    pub hmac_banner: [u8; 20],
    pub hmac_arm9i: [u8; 20],
    pub hmac_arm7i: [u8; 20],
    pub hmac_old_ntr_1: [u8; 20],
    pub hmac_old_ntr_2: [u8; 20],
    pub hmac_arm9_no_secure: [u8; 20],
    pub _pad_0x3b4: [u8; 0xa4c],
    pub twl_debug_args: [u8; 0x180],
    pub rsa_sha1_signature: [u8; 0x80],
}
layout!(TwlHeader, 0x1000, mbk_slot_settings @ 0x180, arm7_mbk_map_settings @ 0x1a0,
    mbk_slotwrprot_wramcnt @ 0x1ac, twl_flags2 @ 0x1bf, arm9i_rom_offset @ 0x1c0,
    device_list_ram_address @ 0x1d4, title_id_low @ 0x230, age_ratings @ 0x2f0, hmac_arm9 @ 0x300,
    twl_debug_args @ 0xe00, rsa_sha1_signature @ 0xf80);

impl TwlHeader {
    pub const fn title_id(&self) -> u64 {
        self.title_id_low as u64 | (self.title_id_high as u64) << 32
    }

    pub const fn mbk_slotwrprot_setting(&self) -> u32 {
        self.mbk_slotwrprot_wramcnt & 0xff_ffff
    }

    pub const fn wramcnt_setting(&self) -> u8 {
        (self.mbk_slotwrprot_wramcnt >> 24) as u8
    }
}

/// Icon and titles of a ROM.
#[doc(alias = "EnvNdsBanner")]
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct NdsBanner {
    pub version: u16,
    pub crc16_v1: u16,
    pub crc16_v2: u16,
    pub crc16_v3: u16,
    pub crc16_v3_twl: u16,
    pub _pad_0x0a: [u8; 0x16],
    pub icon_tiles: [u8; 0x200],
    pub icon_pal: [u16; 16],
    pub title_utf16: [[u16; 128]; 16],
    pub twl_icon_tiles: [[u8; 0x200]; 8],
    pub twl_icon_pal: [[u16; 16]; 8],
    pub twl_anim_seq: [u16; 64],
}
layout!(NdsBanner, 0x23c0, icon_tiles @ 0x20, icon_pal @ 0x220, title_utf16 @ 0x240,
    twl_icon_tiles @ 0x1240, twl_icon_pal @ 0x2240, twl_anim_seq @ 0x2340);

/// NitroFS directory table entry.
#[doc(alias = "EnvNdsDirTableEntry")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(C)]
pub struct NdsDirTableEntry {
    /// Relative to the start of the file name table.
    pub subtable_offset: u32,
    pub file_id_base: u16,
    /// Number of directories for the root, the parent ID for every other directory.
    pub num_dirs_or_parent_id: u16,
}
layout!(NdsDirTableEntry, 8);

/// NitroFS file table entry, relative to the start of the image.
#[doc(alias = "EnvNdsFileTableEntry")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(C)]
pub struct NdsFileTableEntry {
    pub start_offset: u32,
    pub end_offset: u32,
}
layout!(NdsFileTableEntry, 8);

/// Overlay table entry.
#[doc(alias = "EnvNdsOverlay")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(C)]
pub struct NdsOverlay {
    pub overlay_id: u32,
    pub ram_address: u32,
    pub load_size: u32,
    pub bss_size: u32,
    pub ctors_start: u32,
    pub ctors_end: u32,
    pub file_id: u32,
    pub reserved: u32,
}
layout!(NdsOverlay, 0x20);

/// Homebrew arguments passed by the loader.
#[doc(alias = "EnvNdsArgvHeader")]
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct NdsArgvHeader {
    /// [`ENV_NDS_ARGV_MAGIC`] when the rest is valid.
    pub magic: u32,
    pub args_str: u32,
    pub args_str_size: u32,
    pub argc: i32,
    pub argv: u32,
    pub argv_end: u32,
    pub dslink_host_ipv4: u32,
}
layout!(NdsArgvHeader, 0x1c, argc @ 0x0c, argv @ 0x10);

/// Header of the code that returns to the homebrew menu.
#[doc(alias = "EnvNdsBootstubHeader")]
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct NdsBootstubHeader {
    /// [`ENV_NDS_BOOTSTUB_MAGIC`] when the rest is valid.
    pub magic: u64,
    pub arm9_entrypoint: u32,
    pub arm7_entrypoint: u32,
}
layout!(NdsBootstubHeader, 0x10);

/// Information that the firmware leaves in shared main RAM.
#[doc(alias = "EnvFwBootInfo")]
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct FwBootInfo {
    pub card_chip_id_normal: u32,
    pub card_chip_id_secure: u32,
    pub card_header_crc16: u16,
    pub card_secure_crc16: u16,
    /// 1 if the header or logo checksum is wrong.
    pub card_header_bad: u16,
    /// 1 if the secure area was destroyed with [`ENV_NDS_ARM_UNDEF`].
    pub card_secure_invalid: u16,
    pub bios7_crc16: u16,
    pub card_secure_disable: u16,
    pub has_serial_debugger: u16,
    pub rtc_is_bad: u8,
    pub rtc_random: u8,
    pub _pad_0x18: [u8; 0x18],
    pub gba_id: u16,
    pub gba_id_ext: [u8; 3],
    pub gba_flags: u8,
    pub gba_maker_code: u16,
    pub gba_game_code: u32,
    pub vblank_count: u32,
}
layout!(FwBootInfo, 0x40, bios7_crc16 @ 0x10, gba_id @ 0x30, gba_game_code @ 0x38, vblank_count @ 0x3c);

#[doc(alias = "EnvBootParam")]
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct BootParam {
    /// See [`EnvBootSrc`].
    pub boot_src: u16,
    pub _pad_0x02: [u8; MM_ENV_BOOT_PARAM_SZ as usize - 2],
}
layout!(BootParam, 0x40);

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct UserProfile {
    pub favorite_color: u8,
    pub birth_month: u8,
    pub birth_day: u8,
    pub _pad_0x05: u8,
    pub name_ucs2: [u16; ENV_USER_NAME_LEN as usize],
    pub name_len: u8,
    pub _pad_0x1b: u8,
    pub comment_ucs2: [u16; ENV_USER_COMMENT_LEN as usize],
    pub comment_len: u8,
    pub _pad_0x51: u8,
}

impl UserProfile {
    /// User name, limited to the size of the field.
    pub fn name(&self) -> &[u16] {
        &self.name_ucs2[..usize::from(self.name_len).min(self.name_ucs2.len())]
    }

    /// User comment, limited to the size of the field.
    pub fn comment(&self) -> &[u16] {
        &self.comment_ucs2[..usize::from(self.comment_len).min(self.comment_ucs2.len())]
    }
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct UserAlarm {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub _pad_0x55: u8,
    pub flags: u8,
    pub _pad_0x57: u8,
}

/// Two reference points that map raw touch readings to pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(C)]
pub struct TouchCalibration {
    pub raw_x1: u16,
    pub raw_y1: u16,
    pub lcd_x1: u8,
    pub lcd_y1: u8,
    pub raw_x2: u16,
    pub raw_y2: u16,
    pub lcd_x2: u8,
    pub lcd_y2: u8,
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct UserConfig {
    pub flags: u16,
    pub unused_maybe1: u8,
    pub unused_maybe2: u8,
    pub rtc_offset_lo: i32,
    pub rtc_offset_hi: i32,
}

impl UserConfig {
    pub const fn language(&self) -> Option<EnvLanguage> {
        EnvLanguage::from_raw(self.flags as u32 & 7)
    }

    pub const fn gba_on_bottom_lcd(&self) -> bool {
        self.flags & 1 << 3 != 0
    }

    pub const fn dslite_brightness(&self) -> u8 {
        (self.flags >> 4) as u8 & 3
    }

    pub const fn autoboot(&self) -> bool {
        self.flags & 1 << 6 != 0
    }
}

#[doc(alias = "EnvUserSettings")]
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct UserSettings {
    pub version: u8,
    pub _pad_0x01: u8,
    pub user: UserProfile,
    pub alarm: UserAlarm,
    pub touch_calib: TouchCalibration,
    pub config: UserConfig,
}
layout!(UserSettings, 0x70, user @ 0x02, alarm @ 0x52, touch_calib @ 0x58, config @ 0x64);

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct UserSettingsExt {
    pub version: u8,
    pub language: u8,
    pub lang_mask: u16,
    pub _pad_0x78: [u8; 0x86],
}

/// User settings as stored in NVRAM.
#[doc(alias = "EnvUserSettingsNvram")]
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct UserSettingsNvram {
    pub base: UserSettings,
    pub counter: u16,
    pub crc16: u16,
    pub ext: UserSettingsExt,
    pub ext_crc16: u16,
}
layout!(UserSettingsNvram, 0x100, counter @ 0x70, crc16 @ 0x72, ext @ 0x74, ext_crc16 @ 0xfe);

/// Information that calico keeps in shared main RAM.
#[doc(alias = "EnvExtraInfo")]
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct ExtraInfo {
    pub nvram_offset_div8: u16,
    /// See [`EnvConsoleType`].
    pub nvram_console_type: u8,
    pub wlmgr_rssi: u8,
    pub wlmgr_macaddr: [u8; 6],
    pub wlmgr_channel_mask: u16,
    pub pm_chainload_flag: u8,
    pub wlmgr_hdr_headroom_sz: u8,
    pub dldi_features: u16,
    pub dldi_io_type: u32,
}
layout!(ExtraInfo, 0x14, wlmgr_macaddr @ 0x04, pm_chainload_flag @ 0x0c, dldi_features @ 0x0e,
    dldi_io_type @ 0x10);

/// DSi hardware information from `HWINFO_S.dat`.
#[doc(alias = "EnvTwlSecureInfo")]
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct TwlSecureInfo {
    pub lang_mask: u32,
    pub wifi_forbidden: u8,
    pub _pad_0x05: [u8; 3],
    /// See [`EnvTwlRegion`].
    pub region: u8,
    pub serial: [u8; 12],
    pub _pad_0x15: [u8; 3],
}
layout!(TwlSecureInfo, 0x18, region @ 0x08, serial @ 0x09);

/// DSi hardware information from `HWINFO_N.dat`.
#[doc(alias = "EnvTwlNormalInfo")]
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct TwlNormalInfo {
    /// Written to the clock adjustment register of the RTC at boot.
    pub rtc_clockadj: u8,
    pub _pad_0x01: [u8; 3],
    pub movable_seed: [u8; 16],
}
layout!(TwlNormalInfo, 0x14);

/// Location of the DSi Atheros firmware in the memory of the wireless chip.
#[doc(alias = "EnvTwlWlFirmInfo")]
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct TwlWlFirmInfo {
    /// 1 is DWM-W015, 2 is W024, 3 is W028.
    pub kind: u8,
    pub _pad_0x01: u8,
    pub config_crc16: u16,
    pub ram_vars: u32,
    pub ram_base: u32,
    pub ram_size: u32,
}
layout!(TwlWlFirmInfo, 0x10, config_crc16 @ 0x02, ram_vars @ 0x04);

#[doc(alias = "EnvTwlDeviceListEntry")]
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct TwlDeviceListEntry {
    pub letter: u8,
    pub flags: u8,
    /// Combination of [`ENV_TWL_DEV_PERM_R`] and [`ENV_TWL_DEV_PERM_W`].
    pub perms: u8,
    pub _pad_0x3: u8,
    pub name: [u8; 0x10],
    pub path: [u8; 0x40],
}
layout!(TwlDeviceListEntry, 0x54, name @ 0x04, path @ 0x14);

impl TwlDeviceListEntry {
    pub const fn drive(&self) -> Option<EnvTwlDrive> {
        EnvTwlDrive::from_raw(self.flags as u32 & 7)
    }

    pub const fn mount_type(&self) -> Option<EnvTwlMountType> {
        EnvTwlMountType::from_raw(self.flags as u32 >> 3 & 3)
    }

    /// Partition index on the eMMC.
    pub const fn nand_index(&self) -> u8 {
        self.flags >> 5 & 3
    }
}

#[doc(alias = "EnvTwlDeviceList")]
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct TwlDeviceList {
    pub devices: [TwlDeviceListEntry; 11],
    pub _pad_0x39c: [u8; 0x24],
    pub argv0: [u8; 0x40],
}
layout!(TwlDeviceList, 0x400, argv0 @ 0x3c0);

#[doc(alias = "EnvTwlResetFlags")]
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
#[repr(transparent)]
pub struct TwlResetFlags(pub u8);

impl TwlResetFlags {
    pub const WARMBOOT: u8 = 1 << 0;
    pub const SKIP_TLNC: u8 = 1 << 1;
    pub const VALID: u8 = 1 << 7;

    pub const fn is_warmboot(self) -> bool {
        self.0 & Self::WARMBOOT != 0
    }

    pub const fn skip_tlnc(self) -> bool {
        self.0 & Self::SKIP_TLNC != 0
    }

    pub const fn is_valid(self) -> bool {
        self.0 & Self::VALID != 0
    }
}

/// Copy of the SCFG registers made at boot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(C)]
pub struct ScfgBackup {
    pub ext: u32,
    pub other: u16,
}
layout!(ScfgBackup, 8, other @ 4);

impl ScfgBackup {
    pub const fn op(self) -> u8 {
        self.other as u8 & 3
    }

    pub const fn a9rom(self) -> u8 {
        (self.other >> 2) as u8 & 3
    }

    pub const fn a7rom(self) -> u8 {
        (self.other >> 4) as u8 & 7
    }

    pub const fn wl(self) -> bool {
        self.other & 1 << 7 != 0
    }

    pub const fn jtag(self) -> u8 {
        (self.other >> 8) as u8 & 7
    }

    pub const fn clk(self) -> u8 {
        (self.other >> 11) as u8
    }
}

/// `MOD7`
pub const CRT0_MAGIC_ARM7: u32 = 0x3744_4f4d;
/// `MOD9`
pub const CRT0_MAGIC_ARM9: u32 = 0x3944_4f4d;

/// Sections that the startup code moves into place.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
#[repr(C)]
pub struct Crt0LoadList {
    pub lma: u32,
    /// Address of the first [`Crt0LoadListEntry`].
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
#[repr(C)]
pub struct Crt0LoadListEntry {
    pub start: u32,
    pub end: u32,
    pub bss_end: u32,
}

/// Structure right after the first instruction of a program for either processor.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
#[repr(C)]
pub struct Crt0Header {
    pub magic: u32,
    pub flags: u16,
    pub hdr_sz: u16,
    pub ll_ntr: Crt0LoadList,
    pub ll_twl: Crt0LoadList,
}
layout!(Crt0Header, 0x20, ll_ntr @ 0x08, ll_twl @ 0x14);

impl Crt0Header {
    #[doc(alias = "crt0IsValidHeader")]
    pub const fn is_valid(&self, magic: u32) -> bool {
        self.magic == magic && self.flags & 1 != 0
    }
}

/// Structure of ARM9 programs.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
#[repr(C)]
pub struct Crt0Header9 {
    pub base: Crt0Header,
    pub stack_size: u32,
    /// Where the loader puts the DLDI driver, or 0.
    pub dldi_addr: u32,
}
layout!(Crt0Header9, 0x28, stack_size @ 0x20, dldi_addr @ 0x24);

/// Text that the ARM7 hands to the ARM9 for debug output.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct DebugBuffer {
    pub flags: u16,
    pub size: u16,
    pub data: [u8; MM_ENV_FREE_D000_SZ as usize - 4],
}
layout!(DebugBuffer, MM_ENV_FREE_D000_SZ as usize);

pub const DBG_BUF_ALIVE: u16 = 1 << 0;
pub const DBG_BUF_BUSY: u16 = 1 << 1;

/// State that both processors exchange outside of messages.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct TransferRegion {
    /// Channels that the ARM9 handles, one bit each.
    pub arm9_pxi_mask: u32,
    /// Channels that the ARM7 handles, one bit each.
    pub arm7_pxi_mask: u32,
    pub unix_time: u32,
    pub keypad_ext: u16,
    /// [`TOUCH_BUF`] selects the entry of `touch_data` that was written last.
    pub touch_state: u16,
    pub touch_data: [[u16; 4]; 2],
    pub blkdev_sector_count: [u32; 3],
    pub sound_active_ch_mask: u16,
    pub sound_reserved: u16,
    pub exmemcnt_mirror: u16,
}
layout!(TransferRegion, 0x34, unix_time @ 0x08, touch_state @ 0x0e, touch_data @ 0x10,
    blkdev_sector_count @ 0x20, sound_active_ch_mask @ 0x2c, exmemcnt_mirror @ 0x30);
const _: () = assert!(size_of::<TransferRegion>() <= MM_ENV_FREE_FF60_SZ as usize);

pub const TOUCH_BUF: u16 = 1 << 0;
pub const TOUCH_VALID: u16 = 1 << 1;

/// Splits an argument buffer into NUL-terminated strings and yields where each one starts.
///
/// The last byte always counts as a terminator, whatever its value.
#[doc(alias = "build_argv")]
pub fn split_args(args: &[u8]) -> impl Iterator<Item = usize> + '_ {
    let last = args.len().saturating_sub(1);
    let mut next = (!args.is_empty()).then_some(0);
    core::iter::from_fn(move || {
        let start = next?;
        let len = args[start..last].iter().position(|&b| b == 0).unwrap_or(last - start);
        next = Some(start + len + 1).filter(|&p| p < last);
        Some(start)
    })
}

/// CRC-16 with the reflected polynomial 0xa001, the same as the BIOS call.
pub fn crc16(initial: u16, data: &[u8]) -> u16 {
    data.iter().fold(initial, |crc, &byte| {
        (0..8)
            .fold(crc ^ u16::from(byte), |crc, _| crc >> 1 ^ if crc & 1 != 0 { 0xa001 } else { 0 })
    })
}

/// Size of one copy of the user settings in NVRAM. There are two, one after the other.
pub const USER_SETTINGS_SLOT_SZ: usize = size_of::<UserSettingsNvram>();

/// Picks the newer valid copy of the user settings from raw NVRAM data.
///
/// The extended settings of newer consoles replace the language.
pub fn choose_user_settings(
    slots: &[[u8; USER_SETTINGS_SLOT_SZ]; 2],
) -> Option<[u8; size_of::<UserSettings>()]> {
    let half = |slot: &[u8], at: usize| u16::from_le_bytes([slot[at], slot[at + 1]]);
    let load = |slot: &[u8; USER_SETTINGS_SLOT_SZ]| {
        let mut base = [0; size_of::<UserSettings>()];
        base.copy_from_slice(&slot[..size_of::<UserSettings>()]);
        if half(slot, offset_of!(UserSettingsNvram, crc16)) != crc16(0xffff, &base)
            || base[0] != ENV_USER_SETTINGS_VERSION as u8
        {
            return None;
        }
        let ext = offset_of!(UserSettingsNvram, ext);
        let ext_crc = offset_of!(UserSettingsNvram, ext_crc16);
        if half(slot, ext_crc) == crc16(0xffff, &slot[ext..ext_crc])
            && slot[ext] == ENV_USER_SETTINGS_VERSION_EXT as u8
        {
            let flags = offset_of!(UserSettings, config);
            base[flags] = base[flags] & !7 | slot[ext + 1] & 7;
        }
        Some((base, half(slot, offset_of!(UserSettingsNvram, counter))))
    };
    match (load(&slots[0]), load(&slots[1])) {
        (Some((a, count_a)), Some((b, count_b))) => {
            Some(if count_a.wrapping_add(1) & 0x7f == count_b { b } else { a })
        }
        (a, b) => a.or(b).map(|(settings, _)| settings),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_are_split_at_terminators() {
        assert!(split_args(b"").eq([]));
        assert!(split_args(b"fat:/a.nds\0").eq([0]));
        assert!(split_args(b"fat:/a.nds\0-v\0\0x\0").eq([0, 11, 14, 15]));
        assert!(split_args(b"ab\0cd").eq([0, 3]));
    }

    fn settings_slot(counter: u16, language: u8, ext_language: Option<u8>) -> [u8; 0x100] {
        let mut slot = [0u8; 0x100];
        slot[0] = 5;
        slot[0x64] = 0xf8 | language;
        slot[0x70..0x72].copy_from_slice(&counter.to_le_bytes());
        let crc = crc16(0xffff, &slot[..0x70]);
        slot[0x72..0x74].copy_from_slice(&crc.to_le_bytes());
        if let Some(language) = ext_language {
            slot[0x74..0x76].copy_from_slice(&[1, language]);
            let crc = crc16(0xffff, &slot[0x74..0xfe]);
            slot[0xfe..].copy_from_slice(&crc.to_le_bytes());
        }
        slot
    }

    #[test]
    fn crc16_check_value() {
        assert_eq!(crc16(0xffff, b"123456789"), 0x4b37);
    }

    #[test]
    fn newer_valid_settings_win() {
        let language = |a, b| choose_user_settings(&[a, b]).map(|s| s[0x64]);
        let slot = settings_slot;
        assert_eq!(language(slot(4, 1, None), slot(5, 2, None)), Some(0xfa));
        assert_eq!(language(slot(5, 1, None), slot(4, 2, None)), Some(0xf9));
        assert_eq!(language(slot(0x7f, 1, None), slot(0, 2, None)), Some(0xfa));
        assert_eq!(language(slot(4, 1, Some(6)), slot(3, 2, None)), Some(0xfe));
        let mut broken = slot(5, 2, None);
        broken[3] ^= 1;
        assert_eq!(language(slot(4, 1, None), broken), Some(0xf9));
        assert_eq!(language(broken, slot(4, 1, None)), Some(0xf9));
        assert_eq!(language(broken, broken), None);
    }
}
