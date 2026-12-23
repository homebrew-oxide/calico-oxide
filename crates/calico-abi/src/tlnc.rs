// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

/// 'TLNC'
pub const TLNC_MAGIC: u32 = 0x434e4c54;

pub const TLNC_VERSION: u32 = 1;

pub const TLNC_MAX_PARAM_SZ: u32 = 0x2ec;

crate::c_enum! {
    pub enum TlncAppType {
        /// Unspecified
        Unknown = 0,
        /// Boot currently inserted NDS card in Slot 1
        Card = 1,
        /// Boot `nand:/tmp/jump.app`
        Temp = 2,
        /// Boot DSiWare title with the given title ID
        Nand = 3,
        /// Boot app directly from RAM (not fully implemented)
        Ram = 4,
    }
}
