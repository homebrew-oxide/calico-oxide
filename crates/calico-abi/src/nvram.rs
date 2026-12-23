// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

pub const NVRAM_PAGE_SZ: u32 = 0x100;

/// Write In Progress
pub const NVRAM_STATUS_WIP: u32 = 1 << 0;

/// Write Enable Latch
pub const NVRAM_STATUS_WEL: u32 = 1 << 1;

crate::c_enum! {
    pub enum NvramCmd {
        WriteEnable = 6,
        WriteDisable = 4,
        ReadJedec = 0x9f,
        ReadStatus = 5,
        ReadDataBytes = 3,
        ReadDataBytesFast = 0xb,
        PageWrite = 0xa,
        PageProgram = 2,
        PageErase = 0xdb,
        SectorErase = 0xd8,
        EnterDeepSleep = 0xb9,
        LeaveDeepSleep = 0xab,
    }
}
