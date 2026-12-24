// SPDX-License-Identifier: ZPL-2.1
//! Reads files from FAT12, FAT16 and FAT32 volumes, as SD cards have them.
//!
//! This is enough to open a file by its path. It cannot write or list directories.

const SECTOR: usize = 512;
const ENTRY: usize = 32;
const ENTRIES: u32 = (SECTOR / ENTRY) as u32;

const ATTR_VOLUME: u8 = 0x08;
const ATTR_DIRECTORY: u8 = 0x10;
const ATTR_LONG_NAME: u8 = 0x0f;

/// Long names are stored in parts of this many UTF-16 units.
const NAME_PART: usize = 13;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// The disc could not be read.
    Read,
    /// The disc has no such volume, or a broken one.
    Invalid,
    NotFound,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Read => "cannot read the disc",
            Self::Invalid => "no FAT volume, or a broken one",
            Self::NotFound => "no such file",
        })
    }
}

impl core::error::Error for Error {}

/// Disc with sectors of 512 bytes.
pub trait Disc {
    /// Fills `out`, whose length is a multiple of 512, or fails with [`Error::Read`].
    fn read_sectors(&self, first: u32, out: &mut [u8]) -> Result<(), Error>;
}

/// Copy of the sector that was read last.
#[derive(Clone, Debug)]
#[repr(C, align(32))]
struct Cache {
    bytes: [u8; SECTOR],
    sector: Option<u32>,
}

impl Cache {
    const EMPTY: Self = Self { bytes: [0; SECTOR], sector: None };

    fn load(&mut self, disc: &impl Disc, sector: u32) -> Result<&[u8; SECTOR], Error> {
        if self.sector != Some(sector) {
            self.sector = None;
            disc.read_sectors(sector, &mut self.bytes)?;
            self.sector = Some(sector);
        }
        Ok(&self.bytes)
    }
}

fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from(u16_at(bytes, offset)) | u32::from(u16_at(bytes, offset + 2)) << 16
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FatType {
    Fat12,
    Fat16,
    Fat32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Layout {
    kind: FatType,
    /// First sector of the allocation table.
    table: u32,
    /// Root directory of FAT12 and FAT16, which is not in a cluster.
    root: u32,
    root_sectors: u32,
    root_cluster: u32,
    /// First sector of cluster 2.
    data: u32,
    cluster_sectors: u32,
    num_clusters: u32,
}

impl Layout {
    /// Has no files.
    const EMPTY: Self = Self {
        kind: FatType::Fat12,
        table: 0,
        root: 0,
        root_sectors: 0,
        root_cluster: 0,
        data: 0,
        cluster_sectors: 1,
        num_clusters: 0,
    };

    /// Reads the first sector of a volume. Returns `None` if there is none.
    fn parse(boot: &[u8; SECTOR], start: u32) -> Option<Self> {
        let has_jump = matches!(boot[0], 0xeb | 0xe9 | 0xe8);
        let cluster_sectors = u32::from(boot[13]);
        let reserved = u32::from(u16_at(boot, 14));
        let tables = u32::from(boot[16]);
        if u16_at(boot, 510) != 0xaa55
            || !has_jump
            || u16_at(boot, 11) != SECTOR as u16
            || !cluster_sectors.is_power_of_two()
            || reserved == 0
            || !(1..=2).contains(&tables)
        {
            return None;
        }
        let either = |small: u16, large| if small != 0 { small.into() } else { large };
        let table_sectors = either(u16_at(boot, 22), u32_at(boot, 36));
        let sectors = either(u16_at(boot, 19), u32_at(boot, 32));
        // The volume has to end within the 32 bits of sector numbers.
        start.checked_add(sectors)?;

        let root = table_sectors.checked_mul(tables)?.checked_add(reserved)?;
        let root_sectors = u32::from(u16_at(boot, 17)).div_ceil(ENTRIES);
        let data = root.checked_add(root_sectors)?;
        let num_clusters = sectors.checked_sub(data)? / cluster_sectors;
        let (kind, table_bits) = match num_clusters {
            0 => return None,
            1..=0xff5 => (FatType::Fat12, 12),
            0xff6..=0xfff5 => (FatType::Fat16, 16),
            0xfff6..=0xfff_fff5 => (FatType::Fat32, 32),
            _ => return None,
        };
        if u64::from(table_sectors) * SECTOR as u64 * 8 < (u64::from(num_clusters) + 2) * table_bits
            || (kind == FatType::Fat32) != (root_sectors == 0)
        {
            return None;
        }
        Some(Self {
            kind,
            table: start + reserved,
            root: start + root,
            root_sectors,
            root_cluster: if kind == FatType::Fat32 { u32_at(boot, 44) } else { 0 },
            data: start + data,
            cluster_sectors,
            num_clusters,
        })
    }

    fn cluster_sector(&self, cluster: u32) -> Result<u32, Error> {
        let index = cluster.wrapping_sub(2);
        if index >= self.num_clusters {
            return Err(Error::Invalid);
        }
        Ok(self.data + index * self.cluster_sectors)
    }
}

/// Place in a chain of clusters.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Cursor {
    /// Number of clusters before this one.
    index: u32,
    cluster: u32,
}

/// Open file. It belongs to the volume that opened it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FatFile {
    first_cluster: u32,
    size: u32,
    cursor: Cursor,
}

impl FatFile {
    pub fn size(&self) -> u32 {
        self.size
    }
}

/// Entry of a directory.
struct Entry {
    is_dir: bool,
    first_cluster: u32,
    size: u32,
}

/// A FAT volume. It has no files until [`Self::mount`] succeeds.
#[derive(Clone, Debug)]
pub struct FatVolume<D> {
    /// Mount the volume again after changing this.
    pub disc: D,
    layout: Layout,
    table: Cache,
    data: Cache,
}

impl<D: Disc> FatVolume<D> {
    /// This takes more than 1 KB, so it belongs into a `static` rather than on a stack.
    pub const fn new(disc: D) -> Self {
        Self { disc, layout: Layout::EMPTY, table: Cache::EMPTY, data: Cache::EMPTY }
    }

    /// Opens a volume of the disc. This makes all files of the previous one invalid.
    ///
    /// The disc may have a partition table, or be a volume as a whole. `partition` is the number of
    /// a primary partition from 0 on. `None` selects the first one with a FAT file system.
    pub fn mount(&mut self, partition: Option<usize>) -> Result<(), Error> {
        self.layout = Layout::EMPTY;
        self.table.sector = None;
        self.data.sector = None;
        let first = self.data.load(&self.disc, 0)?;
        let mut layout = Layout::parse(first, 0).filter(|_| partition.unwrap_or(0) == 0);
        if layout.is_none() && u16_at(first, 510) == 0xaa55 {
            let table: [u8; 64] = first[446..510].try_into().expect("the range has 64 bytes");
            for (i, entry) in table.as_chunks::<16>().0.iter().enumerate() {
                let start = u32_at(entry, 8);
                let is_wanted = partition.is_none_or(|p| p == i) && layout.is_none();
                if is_wanted && entry[4] != 0 && start != 0 {
                    layout = Layout::parse(self.data.load(&self.disc, start)?, start);
                }
            }
        }
        self.layout = layout.ok_or(Error::Invalid)?;
        Ok(())
    }

    /// The cluster after this one, or `None` at the end of the chain.
    fn next_cluster(&mut self, cluster: u32) -> Result<Option<u32>, Error> {
        // This also checks the number.
        self.layout.cluster_sector(cluster)?;
        let mut bytes = |offset: u32, len: u32| {
            let mut value = 0;
            for i in 0..len {
                let at = offset + i;
                let sector = self.layout.table + at / SECTOR as u32;
                let byte = self.table.load(&self.disc, sector)?[at as usize % SECTOR];
                value |= u32::from(byte) << (8 * i);
            }
            Ok(value)
        };
        let (next, end) = match self.layout.kind {
            FatType::Fat12 => {
                let pair = bytes(cluster + cluster / 2, 2)?;
                (if cluster.is_multiple_of(2) { pair & 0xfff } else { pair >> 4 }, 0xff8)
            }
            FatType::Fat16 => (bytes(cluster * 2, 2)?, 0xfff8),
            FatType::Fat32 => (bytes(cluster * 4, 4)? & 0xfff_ffff, 0xfff_fff8),
        };
        Ok((next < end).then_some(next))
    }

    /// Finds a file. The path starts at the root directory, with or without a slash.
    ///
    /// Names ignore the case of ASCII letters, and may also be the short names of the files.
    pub fn find(&mut self, path: &str) -> Result<FatFile, Error> {
        let mut entry = Entry { is_dir: true, first_cluster: self.layout.root_cluster, size: 0 };
        for name in path.split('/').filter(|name| !name.is_empty() && *name != ".") {
            if !entry.is_dir {
                return Err(Error::NotFound);
            }
            entry = self.find_in(entry.first_cluster, name)?;
        }
        if entry.is_dir || path.ends_with('/') {
            return Err(Error::NotFound);
        }
        let Entry { first_cluster, size, .. } = entry;
        Ok(FatFile { first_cluster, size, cursor: Cursor { index: 0, cluster: first_cluster } })
    }

    fn find_in(&mut self, first_cluster: u32, name: &str) -> Result<Entry, Error> {
        // Entries for the parent directory name the root as cluster 0.
        let mut cluster = if first_cluster == 0 { self.layout.root_cluster } else { first_cluster };
        let mut long_name = LongName::new(name);
        // A directory has at most this many entries, so a chain without an end does no harm.
        let mut sectors_left = 0x1_0000 / ENTRIES;
        loop {
            let (first, count) = if cluster == 0 {
                (self.layout.root, self.layout.root_sectors)
            } else {
                (self.layout.cluster_sector(cluster)?, self.layout.cluster_sectors)
            };
            for sector in first..first + count.min(sectors_left) {
                let raw = self.data.load(&self.disc, sector)?;
                for entry in raw.as_chunks::<ENTRY>().0 {
                    match entry[0] {
                        0 => return Err(Error::NotFound),
                        0xe5 => long_name.reset(),
                        _ if entry[11] & 0x3f == ATTR_LONG_NAME => long_name.add(entry),
                        _ => {
                            let is_match =
                                long_name.take_match(entry) || is_short_name(entry, name);
                            if is_match && entry[11] & ATTR_VOLUME == 0 {
                                let high = match self.layout.kind {
                                    FatType::Fat32 => u16_at(entry, 20),
                                    _ => 0,
                                };
                                return Ok(Entry {
                                    is_dir: entry[11] & ATTR_DIRECTORY != 0,
                                    first_cluster: u32::from(high) << 16
                                        | u32::from(u16_at(entry, 26)),
                                    size: u32_at(entry, 28),
                                });
                            }
                        }
                    }
                }
            }
            sectors_left = sectors_left.saturating_sub(count);
            if cluster == 0 || sectors_left == 0 {
                return Err(Error::NotFound);
            }
            cluster = self.next_cluster(cluster)?.ok_or(Error::NotFound)?;
        }
    }

    /// The cluster of a file that contains `index` whole clusters before it.
    fn seek(&mut self, file: &mut FatFile, index: u32) -> Result<u32, Error> {
        if index < file.cursor.index {
            file.cursor = Cursor { index: 0, cluster: file.first_cluster };
        }
        while file.cursor.index < index {
            let next = self.next_cluster(file.cursor.cluster)?.ok_or(Error::Invalid)?;
            file.cursor = Cursor { index: file.cursor.index + 1, cluster: next };
        }
        Ok(file.cursor.cluster)
    }

    /// Fills `out` with the bytes from `offset` on. Fails at the end of the file.
    pub fn read(&mut self, file: &mut FatFile, offset: u32, out: &mut [u8]) -> Result<(), Error> {
        if u64::from(offset) + out.len() as u64 > file.size.into() {
            return Err(Error::Read);
        }
        let cluster_sectors = self.layout.cluster_sectors;
        let mut sector = offset / SECTOR as u32;
        let mut skip = offset as usize % SECTOR;
        let mut out = out;
        while !out.is_empty() {
            let cluster = self.seek(file, sector / cluster_sectors)?;
            let first = self.layout.cluster_sector(cluster)? + sector % cluster_sectors;
            let len;
            if skip != 0 || out.len() < SECTOR {
                len = (SECTOR - skip).min(out.len());
                let bytes = self.data.load(&self.disc, first)?;
                out[..len].copy_from_slice(&bytes[skip..][..len]);
                skip = 0;
                sector += 1;
            } else {
                let wanted = (out.len() / SECTOR) as u32;
                let mut count = cluster_sectors - sector % cluster_sectors;
                // One transfer for all clusters that follow each other on the disc.
                while count < wanted {
                    let next = self.seek(file, (sector + count) / cluster_sectors)?;
                    if self.layout.cluster_sector(next)? != first + count {
                        break;
                    }
                    count += cluster_sectors;
                }
                let count = count.min(wanted);
                len = count as usize * SECTOR;
                self.disc.read_sectors(first, &mut out[..len])?;
                sector += count;
            }
            out = &mut out[len..];
        }
        Ok(())
    }
}

/// Compares a name with the entries before a file that hold its long name, last part first.
struct LongName<'a> {
    name: &'a str,
    len: usize,
    /// Number and checksum of the part that has to come next.
    expected: Option<(u8, u8)>,
}

impl<'a> LongName<'a> {
    fn new(name: &'a str) -> Self {
        Self { name, len: name.encode_utf16().count(), expected: None }
    }

    fn reset(&mut self) {
        self.expected = None;
    }

    fn add(&mut self, entry: &[u8]) {
        let checksum = entry[13];
        let mut number = entry[0];
        if number & 0x40 != 0 {
            number &= !0x40;
            let is_len = usize::from(number) == self.len.div_ceil(NAME_PART);
            self.expected = is_len.then_some((number, checksum));
        }
        let is_expected = number != 0 && self.expected == Some((number, checksum));
        self.expected =
            (is_expected && self.matches_part(number, entry)).then(|| (number - 1, checksum));
    }

    fn matches_part(&self, number: u8, entry: &[u8]) -> bool {
        let units = [1..11, 14..26, 28..32].into_iter().flatten().step_by(2);
        let mut name = self.name.encode_utf16().skip((usize::from(number) - 1) * NAME_PART);
        for at in units {
            let unit = u16_at(entry, at);
            match name.next() {
                // A name that does not fill its last part ends with 0.
                None => return unit == 0,
                Some(wanted) if !is_same_letter(wanted, unit) => return false,
                Some(_) => {}
            }
        }
        true
    }

    /// Whether the entry of the file belongs to a long name that matched.
    fn take_match(&mut self, entry: &[u8]) -> bool {
        let checksum = entry[..11].iter().fold(0u8, |sum, b| sum.rotate_right(1).wrapping_add(*b));
        self.expected.take() == Some((0, checksum))
    }
}

fn is_same_letter(a: u16, b: u16) -> bool {
    let lower = |unit: u16| match u8::try_from(unit) {
        Ok(byte) => byte.to_ascii_lowercase().into(),
        Err(_) => unit,
    };
    lower(a) == lower(b)
}

fn is_short_name(entry: &[u8], name: &str) -> bool {
    let (base, extension) = entry[..11].split_at(8);
    let (name, name_extension) = match name.rsplit_once('.') {
        Some((base, extension)) if name != ".." => (base, extension),
        _ => (name, ""),
    };
    base.trim_ascii_end().eq_ignore_ascii_case(name.as_bytes())
        && extension.trim_ascii_end().eq_ignore_ascii_case(name_extension.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, collections::BTreeMap, string::String, vec, vec::Vec};

    /// Sectors that are missing are 0.
    #[derive(Clone, Default, Debug)]
    struct Image {
        sectors: BTreeMap<u32, [u8; SECTOR]>,
        transfers: Cell<usize>,
    }

    impl Image {
        fn put(&mut self, sector: u32, offset: usize, bytes: &[u8]) {
            for (i, byte) in bytes.iter().enumerate() {
                let at = offset + i;
                let sector = self.sectors.entry(sector + (at / SECTOR) as u32);
                sector.or_insert([0; SECTOR])[at % SECTOR] = *byte;
            }
        }
    }

    impl Disc for &Image {
        fn read_sectors(&self, first: u32, out: &mut [u8]) -> Result<(), Error> {
            self.transfers.set(self.transfers.get() + 1);
            for (sector, out) in (first..).zip(out.as_chunks_mut::<SECTOR>().0) {
                *out = self.sectors.get(&sector).copied().unwrap_or([0; SECTOR]);
            }
            Ok(())
        }
    }

    const LONG: &str = "A longer name, with dots...nds";
    /// Clusters of the file. 5 to 7 follow each other.
    const CHAIN: [u32; 5] = [9, 5, 6, 7, 4];
    const CLUSTER: usize = 2 * SECTOR;
    const SIZE: usize = 4 * CLUSTER + 700;

    fn content() -> Vec<u8> {
        (0..SIZE).map(|i| (i * 7 + i / 256) as u8).collect()
    }

    fn entry(short: &[u8; 11], attributes: u8, cluster: u32, size: u32) -> [u8; ENTRY] {
        let mut entry = [0; ENTRY];
        entry[..11].copy_from_slice(short);
        entry[11] = attributes;
        entry[20..22].copy_from_slice(&((cluster >> 16) as u16).to_le_bytes());
        entry[26..28].copy_from_slice(&(cluster as u16).to_le_bytes());
        entry[28..].copy_from_slice(&size.to_le_bytes());
        entry
    }

    fn long_entries(name: &str, short: &[u8; 11]) -> Vec<u8> {
        let mut checksum = 0u8;
        for byte in short {
            checksum = checksum.rotate_right(1).wrapping_add(*byte);
        }
        let mut units: Vec<u16> = name.encode_utf16().collect();
        if !units.len().is_multiple_of(NAME_PART) {
            units.push(0);
        }
        units.resize(units.len().next_multiple_of(NAME_PART), 0xffff);
        let mut entries = vec![];
        for (i, part) in units.chunks(NAME_PART).enumerate().rev() {
            let is_last = (i + 1) * NAME_PART == units.len();
            let mut entry = [0; ENTRY];
            entry[0] = (i as u8 + 1) | if is_last { 0x40 } else { 0 };
            entry[11] = ATTR_LONG_NAME;
            entry[13] = checksum;
            let places = (1..11).chain(14..26).chain(28..32).step_by(2);
            for (at, unit) in places.zip(part) {
                entry[at..at + 2].copy_from_slice(&unit.to_le_bytes());
            }
            entries.extend(entry);
        }
        entries
    }

    /// A volume with `/Homebrew/A longer name, with dots...nds` and `/BOOT.NDS`.
    fn add_volume(image: &mut Image, start: u32, kind: FatType) {
        let (clusters, bits, root_sectors) = match kind {
            FatType::Fat12 => (2000u32, 12, 2),
            FatType::Fat16 => (5000, 16, 2),
            FatType::Fat32 => (70_000, 32, 0),
        };
        let table_sectors = ((clusters + 2) * bits).div_ceil(8 * SECTOR as u32);
        let root = 4 + 2 * table_sectors;
        let data = root + root_sectors;
        let sectors = data + clusters * 2;

        let mut boot = [0; SECTOR];
        boot[0] = 0xeb;
        boot[11..13].copy_from_slice(&512u16.to_le_bytes());
        boot[13] = 2;
        boot[14] = 4;
        boot[16] = 2;
        boot[17] = root_sectors as u8 * 16;
        boot[32..36].copy_from_slice(&sectors.to_le_bytes());
        if kind == FatType::Fat32 {
            boot[36..40].copy_from_slice(&table_sectors.to_le_bytes());
            boot[44] = 2;
        } else {
            boot[22..24].copy_from_slice(&(table_sectors as u16).to_le_bytes());
        }
        boot[510..].copy_from_slice(&[0x55, 0xaa]);
        image.put(start, 0, &boot);

        let mut table = vec![0; CLUSTER];
        let mut link = |from: u32, to: u32| {
            let (from, to) = (from as usize, to.to_le_bytes());
            match kind {
                FatType::Fat12 if from % 2 == 0 => {
                    table[from * 3 / 2] = to[0];
                    table[from * 3 / 2 + 1] |= to[1] & 15;
                }
                FatType::Fat12 => {
                    table[from * 3 / 2] |= to[0] << 4;
                    table[from * 3 / 2 + 1] = to[0] >> 4 | to[1] << 4;
                }
                FatType::Fat16 => table[from * 2..][..2].copy_from_slice(&to[..2]),
                // The upper 4 bits mean nothing.
                FatType::Fat32 => {
                    table[from * 4..][..4].copy_from_slice(&[to[0], to[1], to[2], to[3] | 0xa0]);
                }
            }
        };
        link(2, 0xfff_ffff);
        link(3, 8);
        link(8, 0xfff_ffff);
        for pair in CHAIN.windows(2) {
            link(pair[0], pair[1]);
        }
        link(CHAIN[4], 0xfff_ffff);
        image.put(start + 4, 0, &table);

        let cluster = |n: u32| start + data + (n - 2) * 2;
        let root = if kind == FatType::Fat32 { cluster(2) } else { start + root };
        let mut entries = entry(b"BOOT    NDS", ATTR_VOLUME, 0, 0).to_vec();
        entries.extend(long_entries("Homebrew", b"HOMEBREW   "));
        entries.extend(entry(b"HOMEBREW   ", ATTR_DIRECTORY, 3, 0));
        entries.extend(entry(b"BOOT    NDS", 0x20, CHAIN[4], 700));
        image.put(root, 0, &entries);

        // The file comes after a cluster of others, with parts of its name on both sides.
        let mut entries = entry(b".          ", ATTR_DIRECTORY, 3, 0).to_vec();
        entries.extend(entry(b"..         ", ATTR_DIRECTORY, 0, 0));
        let mut deleted = entry(b"ALONGE~1NDS", 0x20, 0, 0);
        deleted[0] = 0xe5;
        while entries.len() < CLUSTER - 2 * ENTRY {
            entries.extend(deleted);
        }
        entries.extend(long_entries(LONG, b"ALONGE~1NDS"));
        entries.extend(entry(b"ALONGE~1NDS", 0x20, CHAIN[0], SIZE as u32));
        image.put(cluster(3), 0, &entries[..CLUSTER]);
        image.put(cluster(8), 0, &entries[CLUSTER..]);
        for (n, part) in CHAIN.into_iter().zip(content().chunks(CLUSTER)) {
            image.put(cluster(n), 0, part);
        }
    }

    fn mount(image: &Image, partition: Option<usize>) -> Result<FatVolume<&Image>, Error> {
        let mut volume = FatVolume::new(image);
        volume.mount(partition).map(|()| volume)
    }

    fn image(kind: FatType) -> Image {
        let mut image = Image::default();
        add_volume(&mut image, 0, kind);
        image
    }

    const KINDS: [FatType; 3] = [FatType::Fat12, FatType::Fat16, FatType::Fat32];

    #[test]
    fn finds_files() {
        for kind in KINDS {
            let image = image(kind);
            let mut volume = mount(&image, None).unwrap();
            assert_eq!(volume.layout.kind, kind);
            let file = volume.find("/Homebrew/A longer name, with dots...nds").unwrap();
            assert_eq!((file.size() as usize, file.first_cluster), (SIZE, CHAIN[0]));
            for path in [
                "homebrew//a LONGER name, with dots...NDS",
                "HOMEBREW/alonge~1.nds",
                "/Homebrew/./../homebrew/ALONGE~1.NDS",
            ] {
                assert_eq!(volume.find(path), Ok(file), "{path}");
            }
            assert_eq!(volume.find("/boot.nds").map(|file| file.size()), Ok(700));
            for path in [
                "",
                "/",
                "Homebrew",
                "boot.nds/",
                "boot.nds/x",
                "boot",
                "boot.nd",
                "Homebrew/A longer name, with dots...nd",
                "Homebrew/A longer name, with dots...nds2",
                "Homebrew/A longer name, ",
                "Homebrew/A longer name",
                "Homebrew/longer name, with dots...nds",
            ] {
                assert_eq!(volume.find(path), Err(Error::NotFound), "{path}");
            }
        }
    }

    #[test]
    fn reads_any_part_of_a_file() {
        let content = content();
        for kind in KINDS {
            let image = image(kind);
            let mut volume = mount(&image, None).unwrap();
            let mut file = volume.find("HOMEBREW/ALONGE~1.NDS").unwrap();
            for offset in [0, 1, 511, 512, 1023, 1024, 3000, SIZE - 1, 100, SIZE] {
                for len in [0, 1, 2, 511, 512, 513, 1500, 4096, SIZE] {
                    let mut out = vec![0; len];
                    let result = volume.read(&mut file, offset as u32, &mut out);
                    match content.get(offset..offset + len) {
                        Some(part) => assert!(result == Ok(()) && out == part, "{offset} {len}"),
                        None => assert_eq!(result, Err(Error::Read)),
                    }
                }
            }
            assert_eq!(volume.read(&mut file, u32::MAX, &mut [0; 2]), Err(Error::Read));
        }
    }

    #[test]
    fn reads_neighboring_clusters_at_once() {
        let image = image(FatType::Fat16);
        let mut volume = mount(&image, None).unwrap();
        let mut file = volume.find("HOMEBREW/ALONGE~1.NDS").unwrap();
        // Loads the sector of the table.
        volume.read(&mut file, 4 * CLUSTER as u32, &mut [0]).unwrap();
        image.transfers.set(0);
        volume.read(&mut file, 0, &mut vec![0; 4 * CLUSTER]).unwrap();
        assert_eq!(image.transfers.get(), 2);
    }

    #[test]
    fn selects_partitions() {
        let mut image = Image::default();
        add_volume(&mut image, 100, FatType::Fat32);
        add_volume(&mut image, 200_000, FatType::Fat12);
        let mut table = [0; 66];
        // Another file system comes first.
        for (i, (kind, start)) in
            [(0x83, 50u32), (0x0c, 100), (0, 0), (1, 200_000)].iter().enumerate()
        {
            table[i * 16 + 4] = *kind;
            table[i * 16 + 8..][..4].copy_from_slice(&start.to_le_bytes());
        }
        table[64..].copy_from_slice(&[0x55, 0xaa]);
        image.put(0, 446, &table);

        let kind = |partition| mount(&image, partition).map(|v| v.layout.kind).ok();
        assert_eq!(kind(None), Some(FatType::Fat32));
        assert_eq!(
            [0, 1, 2, 3, 4].map(|i| kind(Some(i))),
            [None, Some(FatType::Fat32), None, Some(FatType::Fat12), None]
        );
        let mut volume = mount(&image, Some(3)).unwrap();
        let mut file = volume.find("Homebrew/ALONGE~1.NDS").unwrap();
        let mut out = vec![0; SIZE];
        volume.read(&mut file, 0, &mut out).unwrap();
        assert_eq!(out, content());
    }

    #[test]
    fn rejects_broken_volumes() {
        assert_eq!(mount(&Image::default(), None).unwrap_err(), Error::Invalid);
        let good = image(FatType::Fat16);
        for (offset, bytes) in [
            (0, &[0][..]),
            (11, &[0, 4]),
            (13, &[3]),
            (13, &[0]),
            (14, &[0, 0]),
            (16, &[0]),
            (16, &[3]),
            (17, &[0, 0]),
            (22, &[0xff, 0xff]),
            (22, &[1, 0]),
            (32, &[1, 0, 0, 0]),
            (510, &[0]),
        ] {
            let mut image = good.clone();
            image.put(0, offset, bytes);
            assert_eq!(mount(&image, None).unwrap_err(), Error::Invalid, "{offset}");
        }
    }

    #[test]
    fn ends_with_broken_chains() {
        let mut looping = image(FatType::Fat16);
        // The directory leads back to its own first cluster, and the file to nowhere.
        looping.put(4, 8 * 2, &3u16.to_le_bytes());
        looping.put(4, 9 * 2, &0u16.to_le_bytes());
        let mut volume = mount(&looping, None).unwrap();
        assert_eq!(volume.find("Homebrew/missing").unwrap_err(), Error::NotFound);
        let mut file = volume.find("Homebrew/ALONGE~1.NDS").unwrap();
        volume.read(&mut file, 0, &mut [0; CLUSTER]).unwrap();
        assert_eq!(volume.read(&mut file, 0, &mut [0; CLUSTER + 1]), Err(Error::Invalid));
    }

    #[test]
    fn compares_names_beyond_ascii() {
        let mut image = image(FatType::Fat16);
        let name: String = "\u{e9}t\u{e9} \u{3042}\u{1f3ae}.nds".into();
        let mut entries = long_entries(&name, b"TE~1    NDS");
        entries.extend(entry(b"TE~1    NDS", 0x20, 9, 5));
        let volume = mount(&image, None).unwrap();
        let root = volume.layout.root;
        image.put(root, 0, &entries);
        let mut volume = mount(&image, None).unwrap();
        assert_eq!(volume.find(&name).map(|file| file.size()), Ok(5));
        assert_eq!(volume.find("ete \u{3042}\u{1f3ae}.nds"), Err(Error::NotFound));
    }
}
