// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Network packets and the buffers that hold them.

use crate::wire::{Be16, Wire, wire};

calico_abi::c_enum! {
    /// Standard frame EtherType values
    pub enum NetEtherType {
        /// First valid EtherType (lower values are interpreted as packet size)
        First = 0x0600,
        /// Internet Protocol, version 4
        Ipv4 = 0x0800,
        /// Address Resolution Protocol
        Arp = 0x0806,
        /// Internet Protocol, version 6
        Ipv6 = 0x86dd,
        /// Extensible Authentication Protocol over LAN (used by WPA)
        Eapol = 0x888e,
    }
}

pub type MacAddr = [u8; 6];

wire! {
    /// Standard link-layer frame header (Ethernet frame)
    pub struct NetMacHdr = 14 {
        pub dst_mac: MacAddr,
        pub src_mac: MacAddr,
        /// See [`NetEtherType::First`].
        pub len_or_ethertype: Be16,
    }

    /// Standard IEEE 802.2 LLC + SNAP header
    pub struct NetLlcSnapHdr = 8 {
        pub dsap: u8,
        pub ssap: u8,
        pub control: u8,
        pub oui: [u8; 3],
        pub ethertype: Be16,
    }
}

impl NetMacHdr {
    /// Whether an [`NetLlcSnapHdr`] follows.
    pub const fn is_llc_snap(&self) -> bool {
        self.len_or_ethertype.0 < NetEtherType::First as u16
    }
}

impl NetLlcSnapHdr {
    /// Header for a frame of the given [`NetEtherType`].
    pub const fn new(ethertype: Be16) -> Self {
        Self { dsap: 0xaa, ssap: 0xaa, control: 0x03, oui: [0; 3], ethertype }
    }
}

calico_abi::c_enum! {
    /// Network packet heap IDs
    pub enum NetBufPool {
        /// Outgoing packet (TX) pool
        Tx = 0,
        /// Incoming packet (RX) pool
        Rx = 1,
    }
}

/// Number of pools.
#[doc(alias = "NetBufPool_Count")]
pub const NETBUF_NUM_POOLS: usize = 2;

/// Header of a buffer in the memory that both processors share. The storage follows it.
#[doc(alias = "NetBuf")]
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
#[repr(C)]
pub struct NetBufHeader {
    /// Addresses of other buffers in the same list, or 0.
    pub next: u32,
    pub prev: u32,
    pub flags: u16,
    /// Size of the storage.
    pub capacity: u16,
    /// Start of the packet in the storage.
    pub pos: u16,
    pub len: u16,
    /// Addresses of the pool and the list that the buffer belongs to.
    pub system: [u32; 2],
    pub user: [u32; 2],
}
const _: () = {
    assert!(size_of::<NetBufHeader>() == 32);
    assert!(core::mem::offset_of!(NetBufHeader, capacity) == 10);
    assert!(core::mem::offset_of!(NetBufHeader, system) == 16);
    assert!(core::mem::offset_of!(NetBufHeader, user) == 24);
};

/// Buffer sizes that every pool has a list for.
pub const NETBUF_SIZES: [u16; 5] = [128, 256, 512, 1024, 2048];

/// Index of the smallest size in [`NETBUF_SIZES`] that holds `size` bytes.
pub fn size_class(size: usize) -> Option<usize> {
    NETBUF_SIZES.iter().position(|s| usize::from(*s) >= size)
}

/// Buffers of each size in both pools of a packet heap.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HeapLayout {
    pub tx: [u16; NETBUF_SIZES.len()],
    pub rx: [u16; NETBUF_SIZES.len()],
}

impl HeapLayout {
    const MIN: Self = Self { tx: [16, 5, 5, 2, 1], rx: [8, 8, 5, 2, 1] };

    /// Size of the smallest heap.
    #[doc(alias = "WLMGR_MIN_PACKET_MEM_SZ")]
    pub const MIN_SIZE: usize = 53 * size_of::<NetBufHeader>() + 0x4d00;

    /// Divides a heap of `size` bytes. The bits of `allocmap` choose the pool for each buffer above
    /// the minimum: 1 for TX and 0 for RX.
    pub fn new(size: usize, allocmap: u32) -> Option<Self> {
        const HEADER: usize = size_of::<NetBufHeader>();
        let mut left = size.checked_sub(Self::MIN_SIZE)?;
        let mut layout = Self::MIN;
        let mut pattern = allocmap;
        while let Some(class) = NETBUF_SIZES.iter().rposition(|s| HEADER + usize::from(*s) <= left)
        {
            let counts = if pattern & 1 != 0 { &mut layout.tx } else { &mut layout.rx };
            counts[class] += 1;
            left -= HEADER + usize::from(NETBUF_SIZES[class]);
            pattern = pattern >> 1 | pattern << 30;
        }
        Some(layout)
    }

    /// Bytes that all buffers take.
    pub fn size(&self) -> usize {
        self.tx.iter().chain(&self.rx).zip(NETBUF_SIZES.iter().cycle()).fold(0, |sum, (n, s)| {
            sum + usize::from(*n) * (size_of::<NetBufHeader>() + usize::from(*s))
        })
    }
}

/// Packet inside of a larger buffer. Protocols add headers in front of it and data behind it, and
/// remove them again.
pub trait Packet {
    /// The whole buffer.
    fn storage(&self) -> &[u8];
    fn storage_mut(&mut self) -> &mut [u8];

    /// Start of the packet in the buffer, and its size.
    fn extent(&self) -> (usize, usize);

    /// # Panics
    ///
    /// Panics if the packet does not fit into the buffer.
    fn set_extent(&mut self, pos: usize, len: usize);

    /// Values without a fixed meaning. For received packets, the first one is the signal strength.
    fn user_mut(&mut self) -> &mut [u32; 2];

    #[doc(alias = "netbufGet")]
    fn data(&self) -> &[u8] {
        let (pos, len) = self.extent();
        &self.storage()[pos..pos + len]
    }

    fn data_mut(&mut self) -> &mut [u8] {
        let (pos, len) = self.extent();
        &mut self.storage_mut()[pos..pos + len]
    }

    /// Adds `size` bytes in front, if there is enough headroom.
    #[doc(alias = "netbufPushHeader")]
    fn push_header(&mut self, size: usize) -> Option<&mut [u8]> {
        let (pos, len) = self.extent();
        let start = pos.checked_sub(size)?;
        self.set_extent(start, len + size);
        Some(&mut self.data_mut()[..size])
    }

    /// Removes `size` bytes at the front.
    #[doc(alias = "netbufPopHeader")]
    fn pop_header(&mut self, size: usize) -> Option<&mut [u8]> {
        let (pos, len) = self.extent();
        self.set_extent(pos + size, len.checked_sub(size)?);
        Some(&mut self.storage_mut()[pos..pos + size])
    }

    /// Adds `size` bytes at the end, if there is enough room.
    #[doc(alias = "netbufPushTrailer")]
    fn push_trailer(&mut self, size: usize) -> Option<&mut [u8]> {
        let (pos, len) = self.extent();
        if size > self.storage().len() - pos - len {
            return None;
        }
        self.set_extent(pos, len + size);
        Some(&mut self.data_mut()[len..])
    }

    /// Removes `size` bytes at the end.
    #[doc(alias = "netbufPopTrailer")]
    fn pop_trailer(&mut self, size: usize) -> Option<&mut [u8]> {
        let (pos, len) = self.extent();
        let left = len.checked_sub(size)?;
        self.set_extent(pos, left);
        Some(&mut self.storage_mut()[pos + left..pos + len])
    }

    /// Adds a structure in front.
    #[doc(alias = "netbufPushHeaderType")]
    fn push_front<T: Wire>(&mut self, value: &T) -> Option<()> {
        self.push_header(T::SIZE).map(|out| value.encode(out))
    }

    /// Removes a structure at the front.
    #[doc(alias = "netbufPopHeaderType")]
    fn pop_front<T: Wire>(&mut self) -> Option<T> {
        self.pop_header(T::SIZE).map(|bytes| T::decode(bytes))
    }

    /// Adds a structure at the end.
    #[doc(alias = "netbufPushTrailerType")]
    fn push_back<T: Wire>(&mut self, value: &T) -> Option<()> {
        self.push_trailer(T::SIZE).map(|out| value.encode(out))
    }

    /// Removes a structure at the end.
    #[doc(alias = "netbufPopTrailerType")]
    fn pop_back<T: Wire>(&mut self) -> Option<T> {
        self.pop_trailer(T::SIZE).map(|bytes| T::decode(bytes))
    }
}

/// Source of buffers.
pub trait PacketAllocator {
    type Packet: Packet;

    /// Returns a packet of `len` arbitrary bytes with room for `headroom` bytes in front.
    fn alloc(&self, headroom: usize, len: usize, pool: NetBufPool) -> Option<Self::Packet>;
}

#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use std::{vec, vec::Vec};

    #[derive(Clone, PartialEq, Eq, Debug)]
    pub struct VecPacket {
        pub storage: Vec<u8>,
        pub pos: usize,
        pub len: usize,
        pub user: [u32; 2],
    }

    impl VecPacket {
        pub fn new(headroom: usize, data: &[u8]) -> Self {
            let mut storage = vec![0xee; headroom];
            storage.extend_from_slice(data);
            storage.resize(storage.len().next_multiple_of(128), 0xee);
            Self { storage, pos: headroom, len: data.len(), user: [0; 2] }
        }
    }

    impl Packet for VecPacket {
        fn storage(&self) -> &[u8] {
            &self.storage
        }

        fn storage_mut(&mut self) -> &mut [u8] {
            &mut self.storage
        }

        fn extent(&self) -> (usize, usize) {
            (self.pos, self.len)
        }

        fn set_extent(&mut self, pos: usize, len: usize) {
            assert!(pos + len <= self.storage.len());
            (self.pos, self.len) = (pos, len);
        }

        fn user_mut(&mut self) -> &mut [u32; 2] {
            &mut self.user
        }
    }

    pub struct VecAllocator;

    impl PacketAllocator for VecAllocator {
        type Packet = VecPacket;

        fn alloc(&self, headroom: usize, len: usize, _: NetBufPool) -> Option<VecPacket> {
            Some(VecPacket::new(headroom, &vec![0xcc; len]))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{fake::VecPacket, *};

    #[test]
    fn headers_and_trailers() {
        let mut p = VecPacket::new(20, b"payload");
        assert!(p.push_header(21).is_none());
        let mac = NetMacHdr {
            dst_mac: [1; 6],
            src_mac: [2; 6],
            len_or_ethertype: Be16(NetEtherType::Ipv4 as u16),
        };
        p.push_front(&mac).unwrap();
        assert_eq!(p.extent(), (6, 21));
        assert_eq!(&p.data()[12..16], b"\x08\x00pa");
        assert_eq!(p.pop_front::<NetMacHdr>(), Some(mac));
        assert_eq!(p.data(), b"payload");

        assert_eq!(p.push_trailer(102), None);
        p.push_trailer(101).unwrap().fill(7);
        assert_eq!(p.pop_trailer(101).unwrap(), [7; 101]);
        assert_eq!(p.pop_back::<[u8; 4]>().as_ref(), Some(b"load"));
        assert_eq!(p.pop_header(4), None);
        assert_eq!(p.pop_trailer(4), None);
        assert_eq!(p.data(), b"pay");
    }

    #[test]
    fn heap_layouts() {
        assert_eq!(HeapLayout::new(HeapLayout::MIN_SIZE - 1, 0), None);
        assert_eq!(HeapLayout::new(HeapLayout::MIN_SIZE, 7), Some(HeapLayout::MIN));
        assert_eq!(HeapLayout::MIN.size(), HeapLayout::MIN_SIZE);
        // The default heap of the C library.
        let size = HeapLayout::MIN_SIZE + 7 * (32 + 2048);
        let layout = HeapLayout::new(size, 0b111).unwrap();
        assert_eq!((layout.tx[4], layout.rx[4]), (4, 5));
        assert_eq!(layout.size(), size);
        // Smaller buffers use up the rest.
        let size = HeapLayout::MIN_SIZE + 32 + 1024 + 32 + 128 + 100;
        let layout = HeapLayout::new(size, 0b01).unwrap();
        assert_eq!((layout.tx, layout.rx), ([16, 5, 5, 3, 1], [9, 8, 5, 2, 1]));
    }

    #[test]
    fn size_classes() {
        assert_eq!(size_class(0), Some(0));
        assert_eq!(size_class(128), Some(0));
        assert_eq!(size_class(129), Some(1));
        assert_eq!(size_class(2048), Some(4));
        assert_eq!(size_class(2049), None);
    }
}
