// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! File system inside of DS ROM images.
//!
//! Files have IDs below [`NITROROM_ROOT_DIR`], directories start there.

use crate::env::{NdsDirTableEntry, NdsFileTableEntry, NdsHeader};

/// ID of the root directory.
pub const NITROROM_ROOT_DIR: u16 = 0xf000;
/// Maximum length of a name in bytes.
pub const NITROROM_NAME_MAX: usize = 0x7f;

/// Place of a file, relative to the start of the image.
pub type NitroRomFile = NdsFileTableEntry;
pub type NitroRomDir = NdsDirTableEntry;

const FILE_ENTRY: u32 = size_of::<NitroRomFile>() as u32;
const DIR_ENTRY: u32 = size_of::<NitroRomDir>() as u32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// The ROM could not be read.
    Read,
    /// The ROM has no file system, or a broken one.
    Invalid,
    NotFound,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Read => "cannot read the ROM",
            Self::Invalid => "invalid ROM file system",
            Self::NotFound => "no such file or directory",
        })
    }
}

impl core::error::Error for Error {}

/// Gives access to the bytes of a ROM.
#[doc(alias = "NitroRomIface")]
pub trait RomReader {
    /// Fills `out` with the bytes from `offset` on, or fails with [`Error::Read`].
    fn read(&self, offset: u32, out: &mut [u8]) -> Result<(), Error>;
}

impl<R: RomReader + ?Sized> RomReader for &R {
    fn read(&self, offset: u32, out: &mut [u8]) -> Result<(), Error> {
        (**self).read(offset, out)
    }
}

/// Where the parts of a file system are.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct NitroRomParams {
    /// Start of the file allocation table.
    pub fat_offset: u32,
    pub fat_sz: u32,
    /// Start of the file name table.
    pub fnt_offset: u32,
    pub fnt_sz: u32,
    /// Start of the file data, usually 0.
    pub img_offset: u32,
}

impl NitroRomParams {
    pub fn from_header(header: &NdsHeader) -> Self {
        Self {
            fat_offset: header.fat_rom_offset,
            fat_sz: header.fat_size,
            fnt_offset: header.fnt_rom_offset,
            fnt_sz: header.fnt_size,
            img_offset: 0,
        }
    }
}

/// Open file system.
///
/// It reads the tables from the ROM whenever it needs them, so it takes no memory for them.
#[derive(Clone, Copy, Debug)]
pub struct NitroRom<R> {
    reader: R,
    params: NitroRomParams,
    num_files: u16,
    num_dirs: u16,
}

impl<R: RomReader> NitroRom<R> {
    #[doc(alias = "nitroromOpen")]
    pub fn open(reader: R, params: &NitroRomParams) -> Result<Self, Error> {
        let max_fat = u32::from(NITROROM_ROOT_DIR) * FILE_ENTRY;
        if !(FILE_ENTRY..=max_fat).contains(&params.fat_sz) || params.fnt_sz < DIR_ENTRY {
            return Err(Error::Invalid);
        }
        let num_files = (params.fat_sz / FILE_ENTRY) as u16;
        let mut rom = Self { reader, params: *params, num_files, num_dirs: 1 };
        rom.num_dirs = rom.dir(NITROROM_ROOT_DIR)?.num_dirs_or_parent_id;
        if rom.num_dirs == 0 { Err(Error::Invalid) } else { Ok(rom) }
    }

    /// Ends the use of the file system.
    #[doc(alias = "nitroromClose")]
    pub fn into_reader(self) -> R {
        self.reader
    }

    pub fn num_files(&self) -> u16 {
        self.num_files
    }

    pub fn num_dirs(&self) -> u16 {
        self.num_dirs
    }

    /// Reads from anywhere in the ROM.
    #[doc(alias = "nitroromRead")]
    pub fn read(&self, offset: u32, out: &mut [u8]) -> Result<(), Error> {
        self.reader.read(offset, out)
    }

    fn table_entry(&self, table: u32, index: u16) -> Result<(u32, [u8; 4]), Error> {
        let mut raw = [0; 8];
        self.read(table.wrapping_add(u32::from(index) * 8), &mut raw)?;
        let [a, b, c, d, rest @ ..] = raw;
        Ok((u32::from_le_bytes([a, b, c, d]), rest))
    }

    /// Place of a file, relative to [`NitroRomParams::img_offset`].
    pub fn file(&self, file_id: u16) -> Result<NitroRomFile, Error> {
        if file_id >= self.num_files {
            return Err(Error::NotFound);
        }
        let (start_offset, end) = self.table_entry(self.params.fat_offset, file_id)?;
        Ok(NitroRomFile { start_offset, end_offset: u32::from_le_bytes(end) })
    }

    fn dir(&self, dir_id: u16) -> Result<NitroRomDir, Error> {
        let index = dir_id.wrapping_sub(NITROROM_ROOT_DIR);
        if index >= self.num_dirs {
            return Err(Error::NotFound);
        }
        let (subtable_offset, [f0, f1, p0, p1]) =
            self.table_entry(self.params.fnt_offset, index)?;
        Ok(NitroRomDir {
            subtable_offset,
            file_id_base: u16::from_le_bytes([f0, f1]),
            num_dirs_or_parent_id: u16::from_le_bytes([p0, p1]),
        })
    }

    /// Offset of a file in the ROM.
    #[doc(alias = "nitroromGetFileOffset")]
    pub fn file_offset(&self, file_id: u16) -> Result<u32, Error> {
        Ok(self.params.img_offset.wrapping_add(self.file(file_id)?.start_offset))
    }

    #[doc(alias = "nitroromGetFileSize")]
    pub fn file_size(&self, file_id: u16) -> Result<u32, Error> {
        let file = self.file(file_id)?;
        Ok(file.end_offset.wrapping_sub(file.start_offset))
    }

    /// Reads from `offset` within a file. This does not stop at the end of the file.
    #[doc(alias = "nitroromReadFile")]
    pub fn read_file(&self, file_id: u16, offset: u32, out: &mut [u8]) -> Result<(), Error> {
        self.read(self.file_offset(file_id)?.wrapping_add(offset), out)
    }

    /// Opens a file to read it piece by piece.
    pub fn open_file(&self, file_id: u16) -> Result<FileReader<'_, R>, Error> {
        Ok(FileReader {
            rom: self,
            start: self.file_offset(file_id)?,
            size: self.file_size(file_id)?,
            position: 0,
        })
    }

    /// The directory that contains `dir_id`. The root contains itself.
    #[doc(alias = "nitroromGetParentDir")]
    pub fn parent_dir(&self, dir_id: u16) -> Result<u16, Error> {
        if dir_id == NITROROM_ROOT_DIR {
            return Ok(NITROROM_ROOT_DIR);
        }
        Ok(self.dir(dir_id)?.num_dirs_or_parent_id)
    }

    /// Lists a directory.
    #[doc(alias = "nitroromOpenIter")]
    pub fn read_dir(&self, dir_id: u16) -> Result<NitroRomIter<'_, R>, Error> {
        let dir = self.dir(dir_id)?;
        let start = self.params.fnt_offset.wrapping_add(dir.subtable_offset);
        Ok(NitroRomIter {
            rom: self,
            start,
            cursor: start,
            first_file_id: dir.file_id_base,
            file_id: dir.file_id_base,
        })
    }

    /// Finds a file or directory. Names ignore the case of ASCII letters.
    ///
    /// The path starts at `base_dir` unless it begins with a slash.
    #[doc(alias = "nitroromResolvePath")]
    pub fn resolve_path(&self, base_dir: u16, path: impl AsRef<[u8]>) -> Result<u16, Error> {
        let path = path.as_ref();
        if !(NITROROM_ROOT_DIR..).contains(&base_dir)
            || base_dir - NITROROM_ROOT_DIR >= self.num_dirs
        {
            return Err(Error::NotFound);
        }
        let mut id = if path.starts_with(b"/") { NITROROM_ROOT_DIR } else { base_dir };
        let is_dir_expected = path.ends_with(b"/");
        for name in path.split(|b| *b == b'/').filter(|name| !name.is_empty()) {
            // This fails for files, which cannot contain anything.
            let mut entries = self.read_dir(id)?;
            id = match name {
                b"." => id,
                b".." => self.parent_dir(id)?,
                _ => entries
                    .find(|entry| entry.name().eq_ignore_ascii_case(name))
                    .ok_or(Error::NotFound)?
                    .id(),
            };
        }
        if is_dir_expected && id < NITROROM_ROOT_DIR {
            return Err(Error::NotFound);
        }
        Ok(id)
    }
}

/// Open file with a position, from [`NitroRom::open_file`].
#[derive(Clone, Copy, Debug)]
pub struct FileReader<'a, R> {
    rom: &'a NitroRom<R>,
    start: u32,
    size: u32,
    position: u32,
}

impl<R> FileReader<'_, R> {
    /// Size of the file in bytes.
    pub fn size(&self) -> u32 {
        self.size
    }

    pub fn position(&self) -> u32 {
        self.position
    }

    /// Moves the position, which can be behind the end of the file.
    pub fn set_position(&mut self, position: u32) {
        self.position = position;
    }
}

impl<R: RomReader> FileReader<'_, R> {
    /// Reads from the position on and moves it. Returns the number of bytes, which is smaller than
    /// `out` only at the end of the file.
    pub fn read(&mut self, out: &mut [u8]) -> Result<usize, Error> {
        let rest = self.size.saturating_sub(self.position);
        let len = out.len().min(rest as usize);
        if len > 0 {
            self.rom.read(self.start.wrapping_add(self.position), &mut out[..len])?;
            self.position += len as u32;
        }
        Ok(len)
    }
}

/// Lists the entries of a directory. It ends early if the ROM cannot be read.
#[derive(Debug)]
pub struct NitroRomIter<'a, R> {
    rom: &'a NitroRom<R>,
    start: u32,
    cursor: u32,
    first_file_id: u16,
    file_id: u16,
}

impl<R> NitroRomIter<'_, R> {
    /// Starts over.
    #[doc(alias = "nitroromRewindIter")]
    pub fn rewind(&mut self) {
        self.cursor = self.start;
        self.file_id = self.first_file_id;
    }
}

impl<R: RomReader> Iterator for NitroRomIter<'_, R> {
    type Item = NitroRomIterEntry;

    #[doc(alias = "nitroromReadIter")]
    fn next(&mut self) -> Option<NitroRomIterEntry> {
        let mut kind = [0];
        self.rom.read(self.cursor, &mut kind).ok()?;
        let len = kind[0] & 0x7f;
        let is_dir = kind[0] & 0x80 != 0;
        if len == 0 {
            return None;
        }
        // The ID of a directory follows its name.
        let mut raw = [0; NITROROM_NAME_MAX + 2];
        let size = usize::from(len) + if is_dir { 2 } else { 0 };
        self.rom.read(self.cursor.wrapping_add(1), &mut raw[..size]).ok()?;
        self.cursor = self.cursor.wrapping_add(1 + size as u32);

        let id = if is_dir {
            u16::from_le_bytes([raw[size - 2], raw[size - 1]])
        } else {
            let id = self.file_id;
            self.file_id = id.wrapping_add(1);
            id
        };
        Some(NitroRomIterEntry { raw, len, id })
    }
}

/// File or directory within a directory.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NitroRomIterEntry {
    raw: [u8; NITROROM_NAME_MAX + 2],
    len: u8,
    id: u16,
}

impl NitroRomIterEntry {
    pub fn name(&self) -> &[u8] {
        &self.raw[..self.len.into()]
    }

    pub fn id(&self) -> u16 {
        self.id
    }

    pub fn is_dir(&self) -> bool {
        self.id >= NITROROM_ROOT_DIR
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{vec, vec::Vec};

    impl RomReader for Vec<u8> {
        fn read(&self, offset: u32, out: &mut [u8]) -> Result<(), Error> {
            let start = offset as usize;
            out.copy_from_slice(self.get(start..start + out.len()).ok_or(Error::Read)?);
            Ok(())
        }
    }

    const PARAMS: NitroRomParams = NitroRomParams {
        fat_offset: 0x10,
        fat_sz: 24,
        fnt_offset: 0x40,
        fnt_sz: 0x40,
        img_offset: 0,
    };

    /// `/a.txt` (0), `/Data/one` (1), `/Data/two` (2)
    fn rom() -> Vec<u8> {
        let mut rom = vec![0; 0x100];
        for (i, (start, end)) in [(0x80u32, 0x84u32), (0x90, 0xa0), (0xa0, 0xa1)].iter().enumerate()
        {
            rom[0x10 + i * 8..][..4].copy_from_slice(&start.to_le_bytes());
            rom[0x14 + i * 8..][..4].copy_from_slice(&end.to_le_bytes());
        }
        rom[0x40..0x50].copy_from_slice(&[0x10, 0, 0, 0, 0, 0, 2, 0, 0x20, 0, 0, 0, 1, 0, 0, 0xf0]);
        rom[0x50..0x5e].copy_from_slice(b"\x05a.txt\x84Data\x01\xf0\0");
        rom[0x60..0x69].copy_from_slice(b"\x03one\x03two\0");
        rom[0x80..0x84].copy_from_slice(b"abcd");
        rom
    }

    #[test]
    fn lists_directories() {
        let fs = NitroRom::open(rom(), &PARAMS).unwrap();
        assert_eq!((fs.num_files(), fs.num_dirs()), (3, 2));
        let mut root = fs.read_dir(NITROROM_ROOT_DIR).unwrap();
        let list = |iter: &mut NitroRomIter<'_, _>| {
            iter.map(|e| (e.name().to_vec(), e.id(), e.is_dir())).collect::<Vec<_>>()
        };
        let expected = [(b"a.txt".to_vec(), 0, false), (b"Data".to_vec(), 0xf001, true)];
        assert_eq!(list(&mut root), expected);
        root.rewind();
        assert_eq!(list(&mut root), expected);
        assert_eq!(list(&mut fs.read_dir(0xf001).unwrap())[1], (b"two".to_vec(), 2, false));
        assert!(fs.read_dir(0xf002).is_err());
    }

    #[test]
    fn resolves_paths() {
        let fs = NitroRom::open(rom(), &PARAMS).unwrap();
        let find = |base, path: &str| fs.resolve_path(base, path);
        assert_eq!(find(NITROROM_ROOT_DIR, "A.TXT"), Ok(0));
        assert_eq!(find(NITROROM_ROOT_DIR, "/data//./two"), Ok(2));
        assert_eq!(find(0xf001, "../a.txt"), Ok(0));
        assert_eq!(find(0xf001, "/a.txt"), Ok(0));
        assert_eq!(find(0xf001, ""), Ok(0xf001));
        assert_eq!(find(NITROROM_ROOT_DIR, "../.."), Ok(NITROROM_ROOT_DIR));
        for path in ["b", "a.txt/", "a.txt/x", "a.txt/..", "dat"] {
            assert_eq!(find(NITROROM_ROOT_DIR, path), Err(Error::NotFound), "{path}");
        }
        assert_eq!(find(1, "a.txt"), Err(Error::NotFound));
    }

    #[test]
    fn reads_files() {
        let fs = NitroRom::open(rom(), &PARAMS).unwrap();
        assert_eq!((fs.file_offset(0), fs.file_size(1)), (Ok(0x80), Ok(0x10)));
        let mut out = [0; 2];
        fs.read_file(0, 1, &mut out).unwrap();
        assert_eq!(&out, b"bc");
        assert_eq!(fs.file_size(3), Err(Error::NotFound));

        let mut file = fs.open_file(0).unwrap();
        let mut out = [0; 3];
        assert_eq!((file.read(&mut out), &out), (Ok(3), b"abc"));
        assert_eq!((file.read(&mut out), &out, file.position()), (Ok(1), b"dbc", 4));
        assert_eq!(file.read(&mut out), Ok(0));
        file.set_position(9);
        assert_eq!((file.read(&mut out), file.size()), (Ok(0), 4));
        file.set_position(2);
        assert_eq!((file.read(&mut out), &out[..2]), (Ok(2), &b"cd"[..]));

        let empty = NitroRomParams { fat_sz: 0, ..PARAMS };
        assert_eq!(NitroRom::open(rom(), &empty).err(), Some(Error::Invalid));
        assert_eq!(NitroRom::open(vec![], &PARAMS).err(), Some(Error::Read));
    }
}
