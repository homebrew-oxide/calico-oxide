// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

pub const ENV_NIN_LOGO_CRC16: u32 = 0xcf56;

/// '_arg'
pub const ENV_NDS_ARGV_MAGIC: u32 = 0x5f617267;

/// 'bootstub'
pub const ENV_NDS_BOOTSTUB_MAGIC: u64 = 0x62757473746f6f62;

crate::c_enum! {
    pub enum EnvBootSrc {
        /// Unspecified
        Unknown = 0,
        /// Booted from NDS card in Slot 1
        Card = 1,
        /// Booted from DS Download Play
        Wireless = 2,
        /// Booted from DSi SD card or NAND (DSiWare)
        TwlBlk = 3,
        /// Booted directly from RAM
        Ram = 4,
    }
}

/// Expected CRC16 value of the NDS ARM7 BIOS
pub const ENV_BIOS7_CRC16: u32 = 0x5835;

/// ARM undefined opcode used to overwrite invalid data
pub const ENV_NDS_ARM_UNDEF: u32 = 0xe7ffdeff;

/// Current version of user settings structure
pub const ENV_USER_SETTINGS_VERSION: u32 = 5;

/// Current version of extended user settings structure
pub const ENV_USER_SETTINGS_VERSION_EXT: u32 = 1;

/// Maximum user name length, in UCS-2 code units
pub const ENV_USER_NAME_LEN: u32 = 10;

/// Maximum user comment length, in UCS-2 code units
pub const ENV_USER_COMMENT_LEN: u32 = 26;

crate::c_enum! {
    pub enum EnvLanguage {
        Japanese = 0,
        English = 1,
        French = 2,
        German = 3,
        Italian = 4,
        Spanish = 5,
        Chinese = 6,
        Korean = 7,
    }
}

crate::c_enum! {
    pub enum EnvConsoleType {
        DS = 0,
        DSLite = 0x20,
        DSi = 0x57,
        IQueDS = 0x43,
        IQueDSLite = 0x63,
    }
}

crate::c_enum! {
    pub enum EnvTwlRegion {
        JPN = 0,
        USA = 1,
        EUR = 2,
        AUS = 3,
        CHN = 4,
        KOR = 5,
    }
}

/// Specifies write permission in EnvTwlDeviceListEntry::perms
pub const ENV_TWL_DEV_PERM_W: u32 = 1 << 1;

/// Specifies read permission in EnvTwlDeviceListEntry::perms
pub const ENV_TWL_DEV_PERM_R: u32 = 1 << 2;

crate::c_enum! {
    pub enum EnvTwlDrive {
        Sd = 0,
        Nand = 1,
    }
}

crate::c_enum! {
    pub enum EnvTwlMountType {
        /// Physical drive
        Drive = 0,
        /// File mounted as drive
        File = 1,
        /// Folder aliased as drive
        Folder = 2,
    }
}
