// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Launch requests that the system menu of the DSi reads after a reset.

use crate::env::{crc16, layout};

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

/// Which application to launch.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
#[repr(C)]
pub struct TlncData {
    /// 0 is anonymous.
    pub caller_tid: u64,
    /// 0 is the system menu.
    pub target_tid: u64,
    flags: u8,
    _pad: [u8; 7],
}
layout!(TlncData, 24, target_tid @ 8, flags @ 16);

impl TlncData {
    pub const fn new(caller_tid: u64, target_tid: u64, app_type: TlncAppType) -> Self {
        Self { caller_tid, target_tid, flags: 1 | (app_type as u8) << 1, _pad: [0; 7] }
    }

    /// Skips the intro of the system menu.
    pub const fn with_skip_intro(mut self) -> Self {
        self.flags |= 1 << 4;
        self
    }

    /// Does not load the application, which [`TlncAppType::Ram`] needs.
    pub const fn with_skip_load(mut self) -> Self {
        self.flags |= 1 << 6;
        self
    }

    /// The DSi does not check this.
    pub const fn is_valid(&self) -> bool {
        self.flags & 1 != 0
    }

    /// `None` for values that no system uses.
    pub const fn app_type(&self) -> Option<TlncAppType> {
        TlncAppType::from_raw(self.flags as u32 >> 1 & 7)
    }

    pub const fn skips_intro(&self) -> bool {
        self.flags & 1 << 4 != 0
    }

    pub const fn skips_load(&self) -> bool {
        self.flags & 1 << 6 != 0
    }

    fn crc(&self) -> u16 {
        let mut bytes = [0; size_of::<Self>()];
        bytes[..8].copy_from_slice(&self.caller_tid.to_le_bytes());
        bytes[8..16].copy_from_slice(&self.target_tid.to_le_bytes());
        bytes[16] = self.flags;
        bytes[17..].copy_from_slice(&self._pad);
        crc16(0xffff, &bytes)
    }
}

/// [`TlncData`] as it lies in main RAM.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
#[repr(C)]
pub struct TlncArea {
    pub magic: u32,
    pub version: u8,
    pub data_len: u8,
    pub data_crc16: u16,
    pub data: TlncData,
}
layout!(TlncArea, 0x20, data @ 8);

impl TlncArea {
    pub fn new(data: TlncData) -> Self {
        Self {
            magic: TLNC_MAGIC,
            version: TLNC_VERSION as u8,
            data_len: size_of::<TlncData>() as u8,
            data_crc16: data.crc(),
            data,
        }
    }

    /// The request, if the checksum is right.
    pub fn check(&self) -> Option<TlncData> {
        (*self == Self::new(self.data)).then_some(self.data)
    }
}

/// Data for the launched application, as it lies in main RAM.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(C)]
pub struct TlncParamArea {
    pub caller_tid: u64,
    pub _unk_0x008: u8,
    pub flags: u8,
    pub caller_makercode: u16,
    pub head_len: u16,
    pub tail_len: u16,
    pub crc16: u16,
    pub extra: u16,
    pub data: [u8; TLNC_MAX_PARAM_SZ as usize],
}
layout!(TlncParamArea, 0x300, head_len @ 0xc, data @ 0x14);

/// The two parts of the data do not fit into [`TLNC_MAX_PARAM_SZ`] bytes, or there is none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InvalidSize;

impl core::fmt::Display for InvalidSize {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("invalid size of the launch parameters")
    }
}

impl core::error::Error for InvalidSize {}

/// Data for the launched application.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TlncParam {
    area: TlncParamArea,
}

impl TlncParam {
    pub fn new(
        tid: u64,
        makercode: u16,
        extra: u16,
        head: &[u8],
        tail: &[u8],
    ) -> Result<Self, InvalidSize> {
        let mut data = [0; TLNC_MAX_PARAM_SZ as usize];
        let len = head.len() + tail.len();
        data.get_mut(..head.len()).ok_or(InvalidSize)?.copy_from_slice(head);
        data.get_mut(head.len()..len).ok_or(InvalidSize)?.copy_from_slice(tail);
        let mut area = TlncParamArea {
            caller_tid: tid,
            _unk_0x008: 0,
            flags: 3,
            caller_makercode: makercode,
            head_len: head.len() as u16,
            tail_len: tail.len() as u16,
            crc16: 0,
            extra,
            data,
        };
        area.crc16 = area.crc();
        Ok(Self { area })
    }

    /// Takes over data from main RAM, if there is some and the checksum is right.
    pub fn from_area(area: &TlncParamArea) -> Option<Self> {
        let len = u32::from(area.head_len) + u32::from(area.tail_len);
        let valid = area.flags & 2 != 0 && area.crc16 == area.crc() && len <= TLNC_MAX_PARAM_SZ;
        valid.then_some(Self { area: *area })
    }

    pub fn area(&self) -> &TlncParamArea {
        &self.area
    }

    /// Title that made the request.
    pub fn tid(&self) -> u64 {
        self.area.caller_tid
    }

    pub fn makercode(&self) -> u16 {
        self.area.caller_makercode
    }

    pub fn extra(&self) -> u16 {
        self.area.extra
    }

    pub fn head(&self) -> &[u8] {
        &self.area.data[..self.area.head_len.into()]
    }

    pub fn tail(&self) -> &[u8] {
        &self.area.data[self.area.head_len.into()..][..self.area.tail_len.into()]
    }
}

impl TlncParamArea {
    /// Checksum of the area with 0 in place of the checksum itself.
    fn crc(&self) -> u16 {
        let half = u16::to_le_bytes;
        let head = [half(self.caller_makercode), half(self.head_len), half(self.tail_len)];
        let mut crc = crc16(0xffff, &self.caller_tid.to_le_bytes());
        crc = crc16(crc, &[self._unk_0x008, self.flags]);
        crc = crc16(crc, head.as_flattened());
        crc = crc16(crc, &[0, 0]);
        crc = crc16(crc, &half(self.extra));
        crc16(crc, &self.data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests() {
        let data = TlncData::new(3, 1, TlncAppType::Ram).with_skip_intro();
        assert_eq!(data.flags, 0x19);
        assert_eq!((data.app_type(), data.skips_intro()), (Some(TlncAppType::Ram), true));
        let mut area = TlncArea::new(data);
        assert_eq!(area.data_len, 24);
        assert_eq!(area.check(), Some(data));
        area.data.target_tid = 2;
        assert_eq!(area.check(), None);
        assert_eq!(TlncArea::default().check(), None);
    }

    #[test]
    fn parameters() {
        let param = TlncParam::new(7, 0x3130, 5, b"head", b"tail!").unwrap();
        let mut area = *param.area();
        let read = TlncParam::from_area(&area).unwrap();
        assert_eq!((read.head(), read.tail()), (&b"head"[..], &b"tail!"[..]));
        assert_eq!((read.tid(), read.makercode(), read.extra()), (7, 0x3130, 5));
        area.data[0] ^= 1;
        assert_eq!(TlncParam::from_area(&area), None);

        let big = [0; TLNC_MAX_PARAM_SZ as usize];
        assert!(TlncParam::new(0, 0, 0, &big, b"").is_ok());
        assert_eq!(TlncParam::new(0, 0, 0, &big, b"x"), Err(InvalidSize));
    }
}
