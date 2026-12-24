// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Buffers for network packets, in a heap that both processors use.
//!
//! The ARM9 provides the memory when it starts the [wireless manager](crate::wlmgr). Buffers go
//! back to the heap when they are dropped, on either processor.

#![allow(unsafe_code)]

use crate::smutex::SMutex;
use calico_abi::mm::MM_MAINRAM;
use calico_abi::mm_env::{MM_ENV_FREE_FCF0, MM_ENV_FREE_FCF0_SZ};
use calico_dev::mwl::PacketQueue;
use calico_hw::mem::Shared;
use core::{fmt, ptr::NonNull};

pub use calico_dev::netbuf::*;

/// Doubly linked list of free buffers. 0 marks the end.
#[derive(Clone, Copy)]
#[repr(C)]
struct FreeList {
    first: u32,
    last: u32,
}

/// Layout of a pool in shared memory. All zeros is an empty one.
#[repr(C)]
struct Pool {
    lock: SMutex,
    lists: [FreeList; NETBUF_SIZES.len()],
}
const _: () = assert!(
    size_of::<Pool>() == 48 && NETBUF_NUM_POOLS * size_of::<Pool>() <= MM_ENV_FREE_FCF0_SZ as usize
);

#[cfg(target_feature = "v5te")]
const HEADER_SIZE: usize = size_of::<NetBufHeader>();

/// Uses a pool in shared memory.
///
/// # Safety
///
/// `addr` has to be the address of one of the pools.
unsafe fn pool_lock(addr: u32) -> &'static SMutex {
    // SAFETY: the mutex is the first field.
    unsafe { SMutex::at(addr) }
}

fn pool_addr(pool: NetBufPool) -> u32 {
    MM_ENV_FREE_FCF0 + pool as u32 * size_of::<Pool>() as u32
}

fn list_addr(pool: NetBufPool, class: usize) -> u32 {
    let offset = core::mem::offset_of!(Pool, lists) + class * size_of::<FreeList>();
    pool_addr(pool) + offset as u32
}

/// Packet in a buffer of its own.
///
/// ```ignore
/// use calico::netbuf::{NetBuf, NetBufPool, Packet};
///
/// let mut packet = NetBuf::alloc(headroom, 42, NetBufPool::Tx)?;
/// packet.data_mut().fill(0);
/// packet.push_front(&header);
/// ```
pub struct NetBuf(NonNull<NetBufHeader>);

// SAFETY: a buffer has one owner, and nothing about it depends on the thread.
unsafe impl Send for NetBuf {}

/// Writes a header back to memory, where the other processor sees it.
fn flush_header(_addr: u32) {
    #[cfg(target_feature = "v5te")]
    calico_hw::cache::dcache_flush(_addr as usize as *const u8, HEADER_SIZE);
}

/// Changes the header of a buffer in a free list.
///
/// # Safety
///
/// `addr` has to be the address of a buffer whose pool the caller has locked.
unsafe fn update_free(addr: u32, f: impl FnOnce(&mut NetBufHeader)) {
    // SAFETY: the lock gives exclusive access to all free buffers.
    f(unsafe { &mut *(addr as usize as *mut NetBufHeader) });
    flush_header(addr);
}

/// Adds a buffer to a free list.
///
/// # Safety
///
/// The caller owns the buffer at `addr` and has locked the pool of the list.
unsafe fn enqueue(list: Shared<FreeList>, addr: u32) {
    let FreeList { first, last } = list.read();
    // SAFETY: lists only contain buffers of their pool, and the new one belongs to the caller.
    unsafe {
        if last != 0 {
            update_free(last, |h| h.next = addr);
        }
        update_free(addr, |h| (h.next, h.prev) = (0, last));
    }
    list.write(FreeList { first: if last != 0 { first } else { addr }, last: addr });
}

/// Takes the first buffer of a free list.
///
/// # Safety
///
/// The caller has locked the pool of the list.
unsafe fn dequeue(list: Shared<FreeList>) -> Option<NetBuf> {
    let FreeList { first, last } = list.read();
    let buffer = NetBuf(NonNull::new(first as usize as *mut NetBufHeader)?);
    let next = buffer.header().next;
    if next != 0 {
        // SAFETY: the next buffer is still in the list.
        unsafe { update_free(next, |h| h.prev = 0) };
    }
    list.write(FreeList { first: next, last: if next != 0 { last } else { 0 } });
    Some(buffer)
}

impl NetBuf {
    /// Returns a packet of `len` arbitrary bytes, with room for `headroom` bytes in front.
    ///
    /// Interrupt handlers can neither call this nor drop packets.
    #[doc(alias = "netbufAlloc")]
    pub fn alloc(headroom: usize, len: usize, pool: NetBufPool) -> Option<Self> {
        let class = size_class(headroom.checked_add(len)?)?;
        // SAFETY: this is the address of a pool.
        let _lock = unsafe { pool_lock(pool_addr(pool)) }.lock();
        let mut buffer = (class..NETBUF_SIZES.len()).find_map(|class| {
            // SAFETY: the list is in memory that is reserved for the pools, and the pool is locked.
            unsafe { dequeue(Shared::at(list_addr(pool, class))) }
        })?;
        buffer.set_extent(headroom, len);
        Some(buffer)
    }

    fn header(&self) -> &NetBufHeader {
        // SAFETY: the owner of the buffer has exclusive access to it.
        unsafe { self.0.as_ref() }
    }

    fn header_mut(&mut self) -> &mut NetBufHeader {
        // SAFETY: as for `header`.
        unsafe { self.0.as_mut() }
    }

    fn addr(&self) -> u32 {
        self.0.as_ptr() as usize as u32
    }

    fn body(&self) -> *mut u8 {
        self.0.as_ptr().wrapping_add(1).cast()
    }

    fn into_addr(self) -> u32 {
        let addr = self.addr();
        core::mem::forget(self);
        addr
    }

    /// Writes the packet back to memory and returns the message that gives it to the other
    /// processor.
    #[doc(alias = "netbufFlush")]
    pub(crate) fn into_message(self) -> u32 {
        #[cfg(target_feature = "v5te")]
        calico_hw::cache::dcache_flush(
            self.0.as_ptr(),
            HEADER_SIZE + usize::from(self.header().capacity),
        );
        (self.into_addr() - MM_MAINRAM) >> 5
    }

    /// Takes a packet from the other processor.
    ///
    /// # Safety
    ///
    /// `message` has to come from [`Self::into_message`] and be used only once.
    pub(crate) unsafe fn from_message(message: u32) -> Self {
        let addr = MM_MAINRAM + (message << 5);
        // SAFETY: main RAM does not start at 0.
        Self(unsafe { NonNull::new_unchecked(addr as usize as *mut NetBufHeader) })
    }
}

impl Drop for NetBuf {
    #[doc(alias = "netbufFree")]
    fn drop(&mut self) {
        let [pool, list] = self.header().system;
        if pool == 0 {
            return;
        }
        // SAFETY: the buffer has whole cache lines, and nobody needs its contents any more.
        #[cfg(target_feature = "v5te")]
        unsafe {
            calico_hw::cache::dcache_invalidate(self.body(), self.header().capacity.into());
        }
        // SAFETY: the addresses come from `init_pools`, and this buffer is not used after this.
        unsafe {
            let _lock = pool_lock(pool).lock();
            enqueue(Shared::at(list), self.addr());
        }
    }
}

impl Packet for NetBuf {
    fn storage(&self) -> &[u8] {
        // SAFETY: the storage follows the header and belongs to the owner of the buffer.
        unsafe { core::slice::from_raw_parts(self.body(), self.header().capacity.into()) }
    }

    fn storage_mut(&mut self) -> &mut [u8] {
        // SAFETY: as for `storage`.
        unsafe { core::slice::from_raw_parts_mut(self.body(), self.header().capacity.into()) }
    }

    fn extent(&self) -> (usize, usize) {
        let header = self.header();
        (header.pos.into(), header.len.into())
    }

    fn set_extent(&mut self, pos: usize, len: usize) {
        let header = self.header_mut();
        assert!(pos <= header.capacity.into() && len <= usize::from(header.capacity) - pos);
        header.pos = pos as u16;
        header.len = len as u16;
    }

    fn user_mut(&mut self) -> &mut [u32; 2] {
        &mut self.header_mut().user
    }
}

impl fmt::Debug for NetBuf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("NetBuf").field(self.header()).finish()
    }
}

/// Packets that wait for something, oldest first.
#[doc(alias = "NetBufListNode")]
pub struct NetBufQueue {
    first: u32,
    last: u32,
}

impl NetBufQueue {
    pub const fn new() -> Self {
        Self { first: 0, last: 0 }
    }

    /// Takes all packets.
    #[doc(alias = "netbufQueueRemoveAll")]
    pub fn take(&mut self) -> Self {
        core::mem::take(self)
    }

    pub const fn is_empty(&self) -> bool {
        self.first == 0
    }

    #[doc(alias = "netbufQueueAppend")]
    pub fn push(&mut self, mut packet: NetBuf) {
        packet.header_mut().next = 0;
        let addr = packet.into_addr();
        if self.first == 0 {
            self.first = addr;
        } else {
            // SAFETY: the queue owns its packets.
            unsafe { (*(self.last as usize as *mut NetBufHeader)).next = addr };
        }
        self.last = addr;
    }

    #[doc(alias = "netbufQueueRemoveOne")]
    pub fn pop(&mut self) -> Option<NetBuf> {
        let packet = NetBuf(NonNull::new(self.first as usize as *mut NetBufHeader)?);
        self.first = packet.header().next;
        Some(packet)
    }
}

impl Default for NetBufQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl Iterator for NetBufQueue {
    type Item = NetBuf;

    fn next(&mut self) -> Option<NetBuf> {
        self.pop()
    }
}

impl Drop for NetBufQueue {
    fn drop(&mut self) {
        while self.pop().is_some() {}
    }
}

impl PacketQueue<NetBuf> for NetBufQueue {
    const EMPTY: Self = Self::new();

    fn push(&mut self, packet: NetBuf) {
        self.push(packet);
    }

    fn pop(&mut self) -> Option<NetBuf> {
        self.pop()
    }

    fn is_empty(&self) -> bool {
        self.is_empty()
    }
}

/// The heap as the source of packets for the drivers.
#[derive(Clone, Copy, Default, Debug)]
pub struct PacketHeap;

impl PacketAllocator for PacketHeap {
    type Packet = NetBuf;

    fn alloc(&self, headroom: usize, len: usize, pool: NetBufPool) -> Option<NetBuf> {
        NetBuf::alloc(headroom, len, pool)
    }
}

/// Fills the heap. The memory has to be large enough for the layout.
#[cfg(target_feature = "v5te")]
pub(crate) fn init_pools(
    memory: &'static mut [calico_hw::mem::CacheAligned<[u8; 32]>],
    layout: &HeapLayout,
) {
    let size = size_of_val(memory);
    assert!(calico_hw::mem::is_shared(memory.as_ptr()) && layout.size() <= size);
    // The cache may not write old data over packets from the ARM7.
    calico_hw::cache::dcache_flush(memory.as_ptr(), size);

    let mut addr = memory.as_mut_ptr() as usize as u32;
    for (pool, counts) in [(NetBufPool::Tx, &layout.tx), (NetBufPool::Rx, &layout.rx)] {
        // SAFETY: this is the address of a pool.
        let _lock = unsafe { pool_lock(pool_addr(pool)) }.lock();
        for (class, (count, capacity)) in counts.iter().zip(NETBUF_SIZES).enumerate() {
            let list = list_addr(pool, class);
            for _ in 0..*count {
                let system = [pool_addr(pool), list];
                let header = NetBufHeader { capacity, system, ..Default::default() };
                // SAFETY: the buffer lies inside the memory, which nothing else uses any more, and
                // the pool is locked.
                unsafe {
                    (addr as usize as *mut NetBufHeader).write(header);
                    enqueue(Shared::at(list), addr);
                }
                addr += HEADER_SIZE as u32 + u32::from(capacity);
            }
        }
    }
}
