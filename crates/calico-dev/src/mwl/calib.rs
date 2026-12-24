// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Calibration data in the NVRAM of the console.

use crate::{
    netbuf::MacAddr,
    wire::{Wire, wire},
};
use calico_abi::env::crc16;

pub const MWL_CALIB_NVRAM_OFFSET: u32 = 0x02a;
/// Bytes to read from [`MWL_CALIB_NVRAM_OFFSET`].
pub const MWL_CALIB_NVRAM_MAX_SZ: usize = 0x200 - MWL_CALIB_NVRAM_OFFSET as usize;

/// Initial values of the baseband registers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BbRegs(pub [u8; 0x69]);

impl Default for BbRegs {
    fn default() -> Self {
        Self([0; _])
    }
}

impl Wire for BbRegs {
    const SIZE: usize = 0x69;

    fn decode(bytes: &[u8]) -> Self {
        Self(Wire::decode(bytes))
    }

    fn encode(&self, out: &mut [u8]) {
        self.0.encode(out);
    }
}

wire! {
    /// Start of the calibration data. The initial values of the RF chip follow.
    pub struct MwlCalibData = 164 {
        pub crc16: u16,
        /// Bytes from this field on that the checksum covers.
        pub total_len: u16,
        pub unk_0x02e: u8,
        pub version: u8,
        pub unk_0x030: [u8; 6],
        pub mac_addr: MacAddr,
        /// Bits of the channels that this console may use.
        pub enabled_ch_mask: u16,
        pub op_flags: u16,
        /// 2 for the DS, 3 for the DS Lite and later.
        pub rf_type: u8,
        /// 8 or 24.
        pub rf_entry_bits: u8,
        pub rf_num_entries: u8,
        pub rf_num_regs: u8,
        pub mac_reg_init: [u8; 0x20],
        pub bb_reg_init: BbRegs,
        pub pad_0x0cd: u8,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CalibError {
    ReadFailed,
    /// The size does not make sense.
    BadSize,
    BadChecksum,
}

impl core::fmt::Display for CalibError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::ReadFailed => "cannot read the wireless calibration data",
            Self::BadSize => "wireless calibration data with a wrong size",
            Self::BadChecksum => "wireless calibration data with a wrong checksum",
        })
    }
}

impl core::error::Error for CalibError {}

/// Values that select a channel.
pub enum ChannelCalib<'a> {
    /// Commands for the RF chip, the value for baseband register 0x1e, and bits for RF register 9.
    #[doc(alias("MwlChanCalibV2", "MwlChanRegV2"))]
    V2 { rf5: u32, rf6: u32, bb_1e: u8, rf9_bits: u8 },
    /// Pairs of register and value.
    #[doc(alias = "MwlChanCalibV3")]
    V3 { bb: ChannelRegs<'a>, rf: ChannelRegs<'a> },
}

const CHANNELS: usize = 14;

/// Registers with a value for each channel.
#[doc(alias = "MwlChanRegV3")]
pub struct ChannelRegs<'a> {
    regs: &'a [[u8; CHANNELS + 1]],
    channel: usize,
}

impl ChannelRegs<'_> {
    pub fn iter(&self) -> impl Iterator<Item = (u8, u8)> {
        self.regs.iter().map(|reg| (reg[0], reg[1 + self.channel]))
    }
}

/// Calibration data that passed the checks.
#[derive(Debug)]
pub struct Calib {
    raw: [u8; MWL_CALIB_NVRAM_MAX_SZ],
}

impl Calib {
    /// Without data, no channel can be used.
    pub(super) const EMPTY: Self = Self { raw: [0; MWL_CALIB_NVRAM_MAX_SZ] };

    /// Lets `read` fill the data and checks it.
    pub(super) fn load(
        &mut self,
        read: impl FnOnce(&mut [u8; MWL_CALIB_NVRAM_MAX_SZ]) -> bool,
    ) -> Result<(), CalibError> {
        let result = if read(&mut self.raw) { self.check() } else { Err(CalibError::ReadFailed) };
        if result.is_err() {
            *self = Self::EMPTY;
        }
        result
    }

    fn check(&self) -> Result<(), CalibError> {
        let header = self.header();
        let covered = self.raw[2..].get(..header.total_len.into()).ok_or(CalibError::BadSize)?;
        if crc16(0, covered) != header.crc16 {
            return Err(CalibError::BadChecksum);
        }
        self.channel(CHANNELS - 1).map(|_| ()).ok_or(CalibError::BadSize)
    }

    pub fn header(&self) -> MwlCalibData {
        MwlCalibData::decode(&self.raw)
    }

    pub(super) fn is_loaded(&self) -> bool {
        self.header().total_len != 0
    }

    /// Bits of an entry, and a flag for the controller.
    pub(super) fn rf_entry_format(&self) -> (u8, bool) {
        rf_entry_format(&self.header())
    }

    /// Commands that set up the RF chip.
    pub(super) fn rf_commands(&self) -> impl Iterator<Item = u32> {
        let header = self.header();
        let entries = &self.raw[MwlCalibData::SIZE..];
        entries
            .chunks_exact(rf_entry_len(&header).max(1))
            .take(header.rf_num_entries.into())
            .zip(0..)
            .map(
                move |(entry, i)| {
                    if header.rf_type == 3 {
                        rf3_command(i, entry[0])
                    } else {
                        little_endian(entry)
                    }
                },
            )
    }

    /// Values for a channel, counted from 0.
    pub fn channel(&self, channel: usize) -> Option<ChannelCalib<'_>> {
        let header = self.header();
        let len = rf_entry_len(&header);
        let start = MwlCalibData::SIZE + len * usize::from(header.rf_num_entries);
        let data = self.raw.get(start..)?;
        if channel >= CHANNELS || len > size_of::<u32>() {
            return None;
        }
        if header.rf_type == 3 {
            let (bb_regs, data) = data.split_first()?;
            let (regs, _) = data.as_chunks();
            let (bb, rest) = regs.split_at_checked(usize::from(*bb_regs))?;
            let rf = rest.get(..header.rf_num_regs.into())?;
            Some(ChannelCalib::V3 {
                bb: ChannelRegs { regs: bb, channel },
                rf: ChannelRegs { regs: rf, channel },
            })
        } else {
            let rf = |i: usize| Some(little_endian(data.get(6 * channel + 3 * i..)?.get(..len)?));
            Some(ChannelCalib::V2 {
                rf5: rf(0)?,
                rf6: rf(1)?,
                bb_1e: *data.get(6 * CHANNELS + channel)?,
                rf9_bits: *data.get(7 * CHANNELS + channel)?,
            })
        }
    }
}

// The header is large, so these borrow it instead of decoding it once more on small stacks.
fn rf_entry_format(header: &MwlCalibData) -> (u8, bool) {
    (header.rf_entry_bits & 0x7f, header.rf_entry_bits & 0x80 != 0)
}

fn rf_entry_len(header: &MwlCalibData) -> usize {
    if header.rf_type == 3 { 1 } else { rf_entry_format(header).0.div_ceil(8).into() }
}

pub(super) fn rf3_command(reg: u8, value: u8) -> u32 {
    5 << 16 | u32::from(reg) << 8 | u32::from(value)
}

fn little_endian(bytes: &[u8]) -> u32 {
    bytes.iter().rev().fold(0, |word, byte| word << 8 | u32::from(*byte))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    fn finish(mut raw: [u8; MWL_CALIB_NVRAM_MAX_SZ], len: usize) -> [u8; MWL_CALIB_NVRAM_MAX_SZ] {
        ((len - 2) as u16).encode(&mut raw[2..]);
        crc16(0, &raw[2..len]).encode(&mut raw);
        raw
    }

    fn header(rf_type: u8, rf_entry_bits: u8, rf_num_entries: u8, rf_num_regs: u8) -> MwlCalibData {
        MwlCalibData {
            mac_addr: [0, 9, 0xbf, 1, 2, 3],
            enabled_ch_mask: 0x3ffe,
            rf_type,
            rf_entry_bits,
            rf_num_entries,
            rf_num_regs,
            mac_reg_init: core::array::from_fn(|i| i as u8),
            bb_reg_init: BbRegs([0x55; _]),
            ..Default::default()
        }
    }

    /// Data like that of a DS Lite.
    pub fn sample_v3() -> [u8; MWL_CALIB_NVRAM_MAX_SZ] {
        let mut raw = [0; MWL_CALIB_NVRAM_MAX_SZ];
        header(3, 0x94, 3, 1).encode(&mut raw);
        raw[164..167].copy_from_slice(&[0x10, 0x20, 0x30]);
        raw[167] = 2;
        for (i, reg) in raw[168..].as_chunks_mut::<15>().0.iter_mut().take(3).enumerate() {
            reg[0] = 0x40 + i as u8;
            reg[1..].iter_mut().zip(0..).for_each(|(value, ch)| *value = 16 * i as u8 + ch);
        }
        finish(raw, 168 + 45)
    }

    fn sample_v2() -> [u8; MWL_CALIB_NVRAM_MAX_SZ] {
        let mut raw = [0; MWL_CALIB_NVRAM_MAX_SZ];
        header(2, 24, 2, 0).encode(&mut raw);
        raw[164..170].copy_from_slice(&[1, 2, 3, 4, 5, 6]);
        for (i, byte) in raw[170..170 + 112].iter_mut().enumerate() {
            *byte = i as u8;
        }
        finish(raw, 282)
    }

    fn load(raw: [u8; MWL_CALIB_NVRAM_MAX_SZ]) -> (Calib, Result<(), CalibError>) {
        let mut calib = Calib::EMPTY;
        let result = calib.load(|out| {
            *out = raw;
            true
        });
        (calib, result)
    }

    #[test]
    fn checksum() {
        let mut raw = sample_v3();
        raw[100] ^= 1;
        let (calib, result) = load(raw);
        assert_eq!((calib.is_loaded(), result), (false, Err(CalibError::BadChecksum)));
        raw[2..4].fill(0xff);
        assert_eq!(load(raw).1, Err(CalibError::BadSize));
    }

    #[test]
    fn channel_values() {
        let (calib, result) = load(sample_v3());
        assert_eq!(result, Ok(()));
        assert_eq!(calib.rf_entry_format(), (0x14, true));
        assert_eq!(
            calib.rf_commands().collect::<std::vec::Vec<_>>(),
            [0x5_0010, 0x5_0120, 0x5_0230]
        );
        let Some(ChannelCalib::V3 { bb, rf }) = calib.channel(13) else { panic!() };
        assert_eq!(bb.iter().collect::<std::vec::Vec<_>>(), [(0x40, 13), (0x41, 29)]);
        assert_eq!(rf.iter().collect::<std::vec::Vec<_>>(), [(0x42, 45)]);
        assert!(calib.channel(14).is_none());

        let (calib, result) = load(sample_v2());
        assert_eq!(result, Ok(()));
        assert_eq!(calib.rf_commands().collect::<std::vec::Vec<_>>(), [0x03_0201, 0x06_0504]);
        let Some(ChannelCalib::V2 { rf5, rf6, bb_1e, rf9_bits }) = calib.channel(2) else {
            panic!()
        };
        assert_eq!((rf5, rf6, bb_1e, rf9_bits), (0x0e_0d0c, 0x11_100f, 86, 100));
    }

    #[test]
    fn registers_past_the_end() {
        let mut raw = sample_v3();
        raw[167] = 40;
        let raw = finish(raw, 168 + 45);
        assert_eq!(load(raw).1, Err(CalibError::BadSize));
    }
}
