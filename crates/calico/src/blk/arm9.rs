// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

use super::*;
use crate::{
    pxi::{self, Channel},
    sync::{Mailbox, Mutex},
    thread::{self, SpawnError, Stack},
};
use calico_dev::dldi::DLDI_MAX_ALLOC_SZ;
use calico_hw::{cache, cell::IrqCell, dldi, mem::CacheAligned};

static BOUNCE: Mutex<CacheAligned<[u8; SECTOR]>> = Mutex::new(CacheAligned([0; SECTOR]));

/// Whether the ARM7 can reach the buffer. It has no access to the TCMs.
fn is_reachable(buffer: &[u8], align: usize) -> bool {
    let addr = buffer.as_ptr() as usize;
    addr.is_multiple_of(align) && (MM_MAINRAM as usize..MM_DTCM as usize).contains(&addr)
}

fn request(kind: BlkDevMsgType, dev: BlkDevice) -> u16 {
    BlkDevMsg::new(kind, dev as u32).0 as u16
}

fn transfer(
    kind: BlkDevMsgType,
    dev: BlkDevice,
    addr: *const u8,
    first: u32,
    len: usize,
) -> Result<(), Error> {
    let params = [addr as usize as u32, first, (len / SECTOR) as u32];
    check(pxi::send_with_data_and_receive(Channel::BlkDev, request(kind, dev), &params) != 0)
}

pub fn init() {
    dldi::keep();
    pxi::wait_remote(Channel::BlkDev);
}

pub fn is_present(dev: BlkDevice) -> bool {
    pxi::send_and_receive(Channel::BlkDev, request(BlkDevMsgType::IsPresent, dev).into()) != 0
}

pub fn init_device(dev: BlkDevice) -> Result<(), Error> {
    check(pxi::send_and_receive(Channel::BlkDev, request(BlkDevMsgType::Init, dev).into()) != 0)
}

fn read_direct(dev: BlkDevice, first: u32, buffer: &mut [u8]) -> Result<(), Error> {
    // SAFETY: the range is whole cache lines of the buffer, whose old content does not matter.
    #[allow(unsafe_code)]
    unsafe {
        cache::dcache_invalidate(buffer.as_ptr(), buffer.len())
    };
    transfer(BlkDevMsgType::ReadSectors, dev, buffer.as_mut_ptr(), first, buffer.len())
}

pub fn read_sectors(dev: BlkDevice, first: u32, buffer: &mut [u8]) -> Result<(), Error> {
    if is_reachable(buffer, 32) {
        return read_direct(dev, first, buffer);
    }
    let mut bounce = BOUNCE.lock();
    for (first, sector) in (first..).zip(buffer.as_chunks_mut::<SECTOR>().0) {
        read_direct(dev, first, &mut bounce.0)?;
        *sector = bounce.0;
    }
    Ok(())
}

fn write_direct(dev: BlkDevice, first: u32, buffer: &[u8]) -> Result<(), Error> {
    cache::dcache_flush(buffer.as_ptr(), buffer.len());
    transfer(BlkDevMsgType::WriteSectors, dev, buffer.as_ptr(), first, buffer.len())
}

pub fn write_sectors(dev: BlkDevice, first: u32, buffer: &[u8]) -> Result<(), Error> {
    if is_reachable(buffer, 4) {
        return write_direct(dev, first, buffer);
    }
    let mut bounce = BOUNCE.lock();
    for (first, sector) in (first..).zip(buffer.as_chunks::<SECTOR>().0) {
        bounce.0 = *sector;
        write_direct(dev, first, &bounce.0)?;
    }
    Ok(())
}

/// Function that runs when a device is inserted (`true`) or removed.
#[doc(alias = "BlkDevCallbackFn")]
pub type Callback = fn(BlkDevice, bool);

static CALLBACK: IrqCell<Option<Callback>> = IrqCell::new(None);
static EVENTS: Mailbox<1> = Mailbox::new();
static STACK: Stack<2048> = Stack::new();
static STARTED: Mutex<bool> = Mutex::new(false);

/// Sets the function that a thread of its own calls when a device is inserted or removed.
#[doc(alias = "blkSetDevCallback")]
pub fn set_callback(callback: Option<Callback>) -> Result<(), SpawnError> {
    let mut started = STARTED.lock();
    if callback.is_some() && !*started {
        drop(thread::spawn(&STACK, 0x08, serve_events)?);
        pxi::set_mailbox(Channel::BlkDev, &EVENTS);
        *started = true;
    }
    CALLBACK.with(|c| *c = callback);
    Ok(())
}

fn serve_events() -> i32 {
    loop {
        let message = BlkDevMsg(EVENTS.recv());
        let inserted = match message.kind() {
            Some(BlkDevMsgType::Inserted) => true,
            Some(BlkDevMsgType::Removed) => false,
            _ => continue,
        };
        if let Some(callback) = CALLBACK.with(|c| *c)
            && let Some(dev) = BlkDevice::from_raw(message.immediate())
        {
            callback(dev, inserted);
        }
    }
}

/// Memory for a copy of the DLDI driver.
pub type DldiDump = CacheAligned<[u8; DLDI_MAX_ALLOC_SZ as usize]>;

/// Copies the DLDI driver that the ARM7 loaded, for another program. The buffer has to be in main
/// RAM.
#[doc(alias = "dldiDumpInternal")]
pub fn dump_dldi(out: &mut DldiDump) -> Result<(), Error> {
    check(is_reachable(&out.0, 32))?;
    // SAFETY: the range is whole cache lines of the buffer, whose old content does not matter.
    #[allow(unsafe_code)]
    unsafe {
        cache::dcache_invalidate(out.0.as_ptr(), out.0.len())
    };
    let message = BlkDevMsg::new(BlkDevMsgType::DumpDldi, 0).0 as u16;
    let params = [out.0.as_mut_ptr() as usize as u32];
    check(pxi::send_with_data_and_receive(Channel::BlkDev, message, &params) != 0)
}
