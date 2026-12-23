// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Storage drivers for flash cards that are patched into programs.

pub const DLDI_MAGIC_VAL: u32 = 0xbf8da5ed;
pub const DLDI_MAGIC_STRING_LEN: u32 = 8;
pub const DLDI_FRIENDLY_NAME_LEN: u32 = 48;
pub const DLDI_FIX_ALL: u32 = 1 << 0;
pub const DLDI_FIX_GLUE: u32 = 1 << 1;
pub const DLDI_FIX_GOT: u32 = 1 << 2;
pub const DLDI_FIX_BSS: u32 = 1 << 3;
pub const DLDI_FEATURE_CAN_READ: u32 = 1 << 0;
pub const DLDI_FEATURE_CAN_WRITE: u32 = 1 << 1;
pub const DLDI_FEATURE_SLOT_GBA: u32 = 1 << 4;
pub const DLDI_FEATURE_SLOT_NDS: u32 = 1 << 5;
pub const DLDI_SIZE_MAX: u32 = DLDI_SIZE_16KB;
pub const DLDI_SIZE_16KB: u32 = 14;
pub const DLDI_SIZE_8KB: u32 = 13;
pub const DLDI_SIZE_4KB: u32 = 12;
pub const DLDI_SIZE_2KB: u32 = 11;
pub const DLDI_SIZE_1KB: u32 = 10;
pub const DLDI_MAX_ALLOC_SZ: u32 = 1 << DLDI_SIZE_MAX;

/// Text that identifies a driver, including its terminator.
pub const DLDI_MAGIC_STRING: [u8; DLDI_MAGIC_STRING_LEN as usize] = *b" Chishm\0";

#[doc(alias = "FEATURE_MEDIUM_CANREAD")]
pub const FEATURE_MEDIUM_CAN_READ: u32 = DLDI_FEATURE_CAN_READ;
#[doc(alias = "FEATURE_MEDIUM_CANWRITE")]
pub const FEATURE_MEDIUM_CAN_WRITE: u32 = DLDI_FEATURE_CAN_WRITE;
pub const FEATURE_SLOT_GBA: u32 = DLDI_FEATURE_SLOT_GBA;
pub const FEATURE_SLOT_NDS: u32 = DLDI_FEATURE_SLOT_NDS;

/// Sector index.
#[doc(alias = "sec_t")]
pub type Sector = u32;

/// Checks or changes the state of the device, and returns whether that worked.
#[doc(alias(
    "FN_MEDIUM_STARTUP",
    "FN_MEDIUM_ISINSERTED",
    "FN_MEDIUM_CLEARSTATUS",
    "FN_MEDIUM_SHUTDOWN"
))]
pub type StatusFn = unsafe extern "C" fn() -> bool;
#[doc(alias = "FN_MEDIUM_READSECTORS")]
pub type ReadSectorsFn = unsafe extern "C" fn(first: Sector, count: Sector, out: *mut u8) -> bool;
#[doc(alias = "FN_MEDIUM_WRITESECTORS")]
pub type WriteSectorsFn =
    unsafe extern "C" fn(first: Sector, count: Sector, data: *const u8) -> bool;

/// Functions of a storage driver, as addresses.
#[doc(alias("DISC_INTERFACE", "DISC_INTERFACE_STRUCT"))]
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
#[repr(C)]
pub struct DiscInterface {
    pub io_type: u32,
    /// `DLDI_FEATURE_*`
    pub features: u32,
    /// [`StatusFn`]
    pub startup: u32,
    /// [`StatusFn`]
    pub is_inserted: u32,
    /// [`ReadSectorsFn`]
    pub read_sectors: u32,
    /// [`WriteSectorsFn`]
    pub write_sectors: u32,
    /// [`StatusFn`]
    pub clear_status: u32,
    /// [`StatusFn`]
    pub shutdown: u32,
}

/// Start of a driver.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(C)]
pub struct DldiHeader {
    pub magic_num: u32,
    pub magic_str: [u8; DLDI_MAGIC_STRING_LEN as usize],
    pub version_num: u8,
    pub driver_sz_log2: u8,
    /// `DLDI_FIX_*`
    pub fix_flags: u8,
    pub alloc_sz_log2: u8,
    pub iface_name: [u8; DLDI_FRIENDLY_NAME_LEN as usize],
    pub dldi_start: u32,
    pub dldi_end: u32,
    pub glue_start: u32,
    pub glue_end: u32,
    pub got_start: u32,
    pub got_end: u32,
    pub bss_start: u32,
    pub bss_end: u32,
    pub disc: DiscInterface,
}
const _: () = assert!(
    size_of::<DldiHeader>() == 0x80
        && core::mem::offset_of!(DldiHeader, dldi_start) == 0x40
        && core::mem::offset_of!(DldiHeader, disc) == 0x60
);

impl DldiHeader {
    /// Reads the header of a driver. `None` if this is not one.
    pub fn from_bytes(bytes: &[u8; size_of::<Self>()]) -> Option<Self> {
        let word = |i: usize| u32::from_le_bytes(core::array::from_fn(|j| bytes[i + j]));
        let header = Self {
            magic_num: word(0),
            magic_str: core::array::from_fn(|i| bytes[4 + i]),
            version_num: bytes[0xc],
            driver_sz_log2: bytes[0xd],
            fix_flags: bytes[0xe],
            alloc_sz_log2: bytes[0xf],
            iface_name: core::array::from_fn(|i| bytes[0x10 + i]),
            dldi_start: word(0x40),
            dldi_end: word(0x44),
            glue_start: word(0x48),
            glue_end: word(0x4c),
            got_start: word(0x50),
            got_end: word(0x54),
            bss_start: word(0x58),
            bss_end: word(0x5c),
            disc: DiscInterface {
                io_type: word(0x60),
                features: word(0x64),
                startup: word(0x68),
                is_inserted: word(0x6c),
                read_sectors: word(0x70),
                write_sectors: word(0x74),
                clear_status: word(0x78),
                shutdown: word(0x7c),
            },
        };
        header.is_valid().then_some(header)
    }

    pub fn is_valid(&self) -> bool {
        self.magic_num == DLDI_MAGIC_VAL && self.magic_str == DLDI_MAGIC_STRING
    }

    /// Name of the device.
    pub fn name(&self) -> &[u8] {
        let len = self.iface_name.iter().position(|b| *b == 0);
        &self.iface_name[..len.unwrap_or(self.iface_name.len())]
    }

    /// Size of the driver in bytes, or `None` if it exceeds [`DLDI_MAX_ALLOC_SZ`].
    pub fn driver_size(&self) -> Option<u32> {
        (u32::from(self.driver_sz_log2) <= DLDI_SIZE_MAX).then(|| 1 << self.driver_sz_log2)
    }

    /// Whether the driver works, unlike the placeholder that programs are built with, and fits
    /// into free memory of the ARM7 between `start` and `end`.
    pub fn can_load(&self, start: u32, end: u32) -> bool {
        self.disc.features & DLDI_FEATURE_CAN_READ != 0
            && self.dldi_start.is_multiple_of(4)
            && (start..end).contains(&self.dldi_start)
            && self.driver_size().is_some_and(|size| size <= end - self.dldi_start)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn driver() -> [u8; 0x80] {
        let mut b = [0; 0x80];
        b[..4].copy_from_slice(&DLDI_MAGIC_VAL.to_le_bytes());
        b[4..12].copy_from_slice(&DLDI_MAGIC_STRING);
        b[12..16].copy_from_slice(&[1, 13, 0, 14]);
        b[16..20].copy_from_slice(b"Card");
        b[0x40..0x44].copy_from_slice(&0x380_b000u32.to_le_bytes());
        b[0x60..0x64].copy_from_slice(b"TEST");
        b[0x64] = 0x23;
        b
    }

    #[test]
    fn parses_a_driver() {
        let header = DldiHeader::from_bytes(&driver()).unwrap();
        assert_eq!((header.name(), header.driver_size()), (&b"Card"[..], Some(0x2000)));
        assert!(header.can_load(0x380_a000, 0x380_f000));
        assert!(!header.can_load(0x380_b004, 0x380_f000));
        assert!(!header.can_load(0x380_a000, 0x380_c000));

        let mut stub = header;
        stub.disc.features = 0;
        assert!(!stub.can_load(0x380_a000, 0x380_f000));
        stub.driver_sz_log2 = 15;
        assert_eq!(stub.driver_size(), None);
    }

    #[test]
    fn rejects_other_data() {
        let mut bytes = driver();
        bytes[5] = b'c';
        assert_eq!(DldiHeader::from_bytes(&bytes), None);
        assert_eq!(DldiHeader::from_bytes(&[0; 0x80]), None);
    }
}
