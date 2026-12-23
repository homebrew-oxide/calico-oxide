// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

pub const NTRCARD_SECTOR_SZ: u32 = 0x200;

#[doc(alias = "NTRCARD_CNT_SPI_BAUD")]
pub const fn ntrcard_cnt_spi_baud(n: u32) -> u32 {
    n & 3
}

pub const NTRCARD_CNT_SPI_HOLD: u32 = 1 << 6;

pub const NTRCARD_CNT_SPI_BUSY: u32 = 1 << 7;

pub const NTRCARD_CNT_MODE_ROM: u32 = 0 << 13;

pub const NTRCARD_CNT_MODE_SPI: u32 = 1 << 13;

pub const NTRCARD_CNT_TX_IE: u32 = 1 << 14;

pub const NTRCARD_CNT_ENABLE: u32 = 1 << 15;

#[doc(alias = "NTRCARD_ROMCNT_GAP1_LEN")]
pub const fn ntrcard_romcnt_gap1_len(n: u32) -> u32 {
    n & 0x1fff
}

pub const NTRCARD_ROMCNT_ENCR_DATA: u32 = 1 << 13;

pub const NTRCARD_ROMCNT_ENCR_ENABLE: u32 = 1 << 14;

pub const NTRCARD_ROMCNT_SEED_APPLY: u32 = 1 << 15;

#[doc(alias = "NTRCARD_ROMCNT_GAP2_LEN")]
pub const fn ntrcard_romcnt_gap2_len(n: u32) -> u32 {
    (n & 0x3f) << 16
}

pub const NTRCARD_ROMCNT_ENCR_CMD: u32 = 1 << 22;

pub const NTRCARD_ROMCNT_DATA_READY: u32 = 1 << 23;

#[doc(alias = "NTRCARD_ROMCNT_BLK_SIZE")]
pub const fn ntrcard_romcnt_blk_size(n: u32) -> u32 {
    (n & 7) << 24
}

pub const NTRCARD_ROMCNT_CLK_DIV_5: u32 = 0 << 27;

pub const NTRCARD_ROMCNT_CLK_DIV_8: u32 = 1 << 27;

pub const NTRCARD_ROMCNT_CLK_GAP_ON: u32 = 1 << 28;

pub const NTRCARD_ROMCNT_NO_RESET: u32 = 1 << 29;

pub const NTRCARD_ROMCNT_WRITE: u32 = 1 << 30;

pub const NTRCARD_ROMCNT_START: u32 = 1 << 31;

pub const NTRCARD_ROMCNT_BUSY: u32 = NTRCARD_ROMCNT_START;

crate::c_enum! {
    pub enum NtrCardSpiBaud {
        Mhz4 = 0,
        Mhz2 = 1,
        Mhz1 = 2,
        Khz512 = 3,
    }
}

crate::c_enum! {
    pub enum NtrCardBlkSize {
        Bytes0 = 0,
        Bytes0x200 = 1,
        Bytes0x400 = 2,
        Bytes0x800 = 3,
        Bytes0x1000 = 4,
        Bytes0x2000 = 5,
        Bytes0x4000 = 6,
        Bytes4 = 7,
    }
}
#[allow(non_upper_case_globals)]
impl NtrCardBlkSize {
    pub const Sector: Self = Self::Bytes0x200;
}

crate::c_enum! {
    pub enum NtrCardMode {
        /// Uninitialized/undefined
        None = 0,
        /// Initialization/Unencrypted Load mode (unencrypted commands and data)
        Init = 1,
        /// Secure Area Load mode (Blowfish-encrypted commands, unencrypted or PNG-encrypted data)
        Secure = 2,
        /// Main Data Load mode (PNG-encrypted commands and data)
        Main = 3,
    }
}

crate::c_enum! {
    pub enum NtrCardCmd {
        Init = 0x9f,
        InitGetChipId = 0x90,
        InitRomRead = 0,
        InitEnterSecureNtr = 0x3c,
        InitEnterSecureTwl = 0x3d,
        SecurePngOn = 4,
        SecurePngOff = 6,
        SecureGetChipId = 1,
        SecureReadBlock = 2,
        SecureEnterMain = 0xa,
        MainGetChipId = 0xb8,
        MainRomRead = 0xb7,
        MainGetStatus = 0xd6,
        MainRomRefresh = 0xb5,
    }
}

impl NtrCardBlkSize {
    /// Number of bytes in a block.
    pub const fn bytes(self) -> usize {
        match self {
            Self::Bytes0 => 0,
            Self::Bytes4 => 4,
            _ => (NTRCARD_SECTOR_SZ as usize) << (self as u32 - 1),
        }
    }
}

/// Identification that a card reports.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
#[repr(transparent)]
pub struct NtrChipId(pub u32);

impl NtrChipId {
    pub const fn manufacturer(self) -> u8 {
        self.0 as u8
    }

    pub const fn has_infrared(self) -> bool {
        self.0 >> 16 & 1 != 0
    }

    pub const fn is_nand(self) -> bool {
        self.0 >> 27 & 1 != 0
    }

    /// Whether this is a card of the 3DS.
    pub const fn is_ctr(self) -> bool {
        self.0 >> 28 & 1 != 0
    }

    pub const fn has_refresh(self) -> bool {
        self.0 >> 29 & 1 != 0
    }

    /// Whether this is a card of the DSi.
    pub const fn is_twl(self) -> bool {
        self.0 >> 30 & 1 != 0
    }

    /// Whether the card uses the slower one-transistor memory.
    pub const fn is_1trom(self) -> bool {
        self.0 >> 31 != 0
    }

    /// Size of the ROM in bytes.
    #[doc(alias = "ntrcardCalcChipSize")]
    pub const fn rom_size(self) -> u32 {
        let size = self.0 >> 8 & 0xff;
        if size < 0xf0 { 0x10_0000 * (size + 1) } else { 0x1000_0000 * (0x100 - size) }
    }
}

/// Bits of the control register that depend on the card.
pub const NTRCARD_PARAM_MASK: u32 =
    ntrcard_romcnt_gap1_len(0x1fff) | ntrcard_romcnt_gap2_len(0x3f) | NTRCARD_ROMCNT_CLK_DIV_8;

/// What a card needs to know and what it needs from the console during secure mode.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct NtrCardSecure {
    /// Bits of [`NTRCARD_PARAM_MASK`].
    pub romcnt: u32,
    pub fixed_arg: u32,
    /// Goes up with every command.
    pub counter: u32,
    /// Time that one-transistor cards need for a command, in units of 256 timer clocks.
    pub delay: u16,
    pub is_1trom: bool,
    pub is_twl: bool,
}

impl NtrCardSecure {
    /// Both words of the command that starts secure mode.
    pub const fn enter_command(&self) -> [u32; 2] {
        let command = if self.is_twl {
            NtrCardCmd::InitEnterSecureTwl
        } else {
            NtrCardCmd::InitEnterSecureNtr
        };
        [(command as u32) << 24 | self.fixed_arg & 0xff_ffff, (self.counter & 0xf_ffff) << 8]
    }

    /// Control register for commands, without a block size.
    pub const fn control(&self) -> u32 {
        let gap = if self.is_1trom { 0 } else { NTRCARD_ROMCNT_CLK_GAP_ON };
        self.romcnt & (NTRCARD_PARAM_MASK | NTRCARD_ROMCNT_ENCR_DATA | NTRCARD_ROMCNT_ENCR_ENABLE)
            | NTRCARD_ROMCNT_START
            | NTRCARD_ROMCNT_NO_RESET
            | gap
    }
}

/// Command of the secure mode before its encryption.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NtrCardSecureCmd(pub u64);

impl NtrCardSecureCmd {
    pub const fn new(command: NtrCardCmd, param: u16, fixed: u32, counter: u32) -> Self {
        Self(
            (counter & 0xf_ffff) as u64
                | ((fixed & 0xff_ffff) as u64) << 20
                | (param as u64) << 44
                | (command as u64 & 0xf) << 60,
        )
    }
}

/// Moves the gap before each sector to the start of the transfer, because the hardware ignores it
/// for transfers of 0 and 4 bytes.
pub const fn ntrcard_merge_gaps(romcnt: u32) -> u32 {
    let mask = ntrcard_romcnt_gap2_len(0x3f);
    let gap2 = (romcnt & mask) / ntrcard_romcnt_gap2_len(1);
    (romcnt & !mask) + ntrcard_romcnt_gap1_len(gap2)
}

/// One step of a read with any alignment: which sector to read, and which part of it to use.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SectorPart {
    pub sector: u32,
    pub start: usize,
    pub len: usize,
}

/// First step of a read of `size` bytes at `offset`.
pub const fn ntrcard_first_part(offset: u32, size: usize) -> SectorPart {
    let start = (offset & (NTRCARD_SECTOR_SZ - 1)) as usize;
    let rest = NTRCARD_SECTOR_SZ as usize - start;
    SectorPart {
        sector: offset & !(NTRCARD_SECTOR_SZ - 1),
        start,
        len: if size < rest { size } else { rest },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chip_ids() {
        assert_eq!(NtrChipId(0x0000_07c2).rom_size(), 8 << 20);
        assert_eq!(NtrChipId(0x0000_7fc2).rom_size(), 128 << 20);
        assert_eq!(NtrChipId(0x0000_ffc2).rom_size(), 256 << 20);
        assert_eq!(NtrChipId(0x0000_fec2).rom_size(), 512 << 20);
        let id = NtrChipId(0xc000_7fec);
        assert!(id.is_1trom() && id.is_twl() && !id.has_refresh() && !id.has_infrared());
        assert_eq!(id.manufacturer(), 0xec);
    }

    #[test]
    fn block_sizes() {
        use NtrCardBlkSize::*;
        assert_eq!(
            [Bytes0, Bytes4, Bytes0x200, Bytes0x4000].map(|s| s.bytes()),
            [0, 4, 0x200, 0x4000]
        );
    }

    #[test]
    fn secure_mode_commands() {
        let secure = NtrCardSecure {
            romcnt: 0x0068_1657 | NTRCARD_ROMCNT_WRITE,
            fixed_arg: 0xff12_3456,
            counter: 0xfff_abcd,
            ..Default::default()
        };
        assert_eq!(secure.enter_command(), [0x3c12_3456, 0x0fab_cd00]);
        assert_eq!(secure.control(), 0xb028_1657);
        let slow = NtrCardSecure { is_1trom: true, is_twl: true, ..secure };
        assert_eq!(slow.control(), 0xa028_1657);
        assert_eq!(slow.enter_command()[0], 0x3d12_3456);
        let c = NtrCardSecureCmd::new(NtrCardCmd::SecureReadBlock, 0x1234, 0xab_cdef, 0xf_1111);
        assert_eq!(c.0, 0x2123_4abc_deff_1111);
    }

    #[test]
    fn gaps_are_merged() {
        let romcnt = ntrcard_romcnt_gap1_len(0x100) | ntrcard_romcnt_gap2_len(0x18);
        assert_eq!(ntrcard_merge_gaps(romcnt), ntrcard_romcnt_gap1_len(0x118));
    }

    #[test]
    fn unaligned_reads_are_split() {
        let part = |sector, start, len| SectorPart { sector, start, len };
        assert_eq!(ntrcard_first_part(0x210, 0x1000), part(0x200, 0x10, 0x1f0));
        assert_eq!(ntrcard_first_part(0x210, 8), part(0x200, 0x10, 8));
        assert_eq!(ntrcard_first_part(0x400, 0x1000), part(0x400, 0, 0x200));
    }
}
