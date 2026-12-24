// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

use super::*;
use crate::{
    debug::EmulatorOutput,
    pxi::{self, Channel},
    sync::{Mailbox, Mutex},
    system::{self, is_dsi_mode},
    thread::{self, MIN_PRIO, Stack},
    twlblk,
};
use calico_abi::env::{CRT0_MAGIC_ARM9, Crt0Header9};
use calico_dev::dldi::*;
use calico_hw::{
    cell::IrqCell,
    mem::{APP_NDS_HEADER, EXTRA_INFO, free_wram},
};
use core::{fmt::Write, mem::transmute, slice};

/// Driver in WRAM, which nothing unloads.
#[derive(Clone, Copy)]
struct Driver {
    addr: u32,
    size: u32,
    disc: DiscInterface,
}

static DRIVER: Mutex<Option<Driver>> = Mutex::new(None);
static HAS_DSI_DEVICES: IrqCell<bool> = IrqCell::new(false);
static REQUESTS: Mailbox<8> = Mailbox::new();
static STACK: Stack<2048> = Stack::new();

fn has_dsi_devices() -> bool {
    HAS_DSI_DEVICES.with(|h| *h)
}

fn driver() -> Result<DiscInterface, Error> {
    DRIVER.lock().map(|d| d.disc).ok_or(Error)
}

/// Copies the DLDI driver out of the ARM9 program, while the ARM9 still waits.
#[doc(alias = "_blkShelterDldi")]
pub(crate) fn shelter_dldi() {
    let start = shared_field!(APP_NDS_HEADER, arm9_ram_address).read();
    let size = shared_field!(APP_NDS_HEADER, arm9_size).read();
    let program = start..start.saturating_add(size);
    let fits = |addr: u32, size: usize| {
        addr.is_multiple_of(4)
            && program.contains(&addr)
            && program.end - addr >= size as u32
            && (MM_MAINRAM..MM_DTCM).contains(&addr)
    };

    // The structure comes after the first instruction.
    let module = shared_field!(APP_NDS_HEADER, arm9_entrypoint).read().wrapping_add(4);
    if !fits(module, size_of::<Crt0Header9>()) {
        return;
    }
    // SAFETY: the loader put the program there, and both structures only have integer fields.
    #[allow(unsafe_code)]
    let module = unsafe { (module as usize as *const Crt0Header9).read_volatile() };
    let lma = module.dldi_addr;
    if !module.base.is_valid(CRT0_MAGIC_ARM9) || !fits(lma, size_of::<DldiHeader>()) {
        return;
    }
    // SAFETY: as above.
    #[allow(unsafe_code)]
    let dldi = unsafe { (lma as usize as *const DldiHeader).read_volatile() };
    let free = free_wram();
    if !dldi.can_load(free.start, free.end) {
        if dldi.disc.features & DLDI_FEATURE_CAN_READ != 0 {
            let _ = EmulatorOutput.write_str("ARM7: no memory is free for the flash card driver\n");
        }
        return;
    }
    let Some(size) = dldi.driver_size().filter(|size| fits(lma, *size as usize)) else {
        return;
    };
    // SAFETY: the source lies inside the loaded program, and the target in WRAM that nothing uses.
    #[allow(unsafe_code)]
    unsafe {
        let source = lma as usize as *const u32;
        let target = dldi.dldi_start as usize as *mut u32;
        core::ptr::copy(source, target, size as usize / 4);
    }

    let DiscInterface { features, io_type, .. } = dldi.disc;
    *DRIVER.lock() = Some(Driver { addr: dldi.dldi_start, size, disc: dldi.disc });
    shared_field!(EXTRA_INFO, dldi_features).write(features as u16);
    shared_field!(EXTRA_INFO, dldi_io_type).write(io_type);

    let mut slots = 0;
    if features & DLDI_FEATURE_SLOT_GBA != 0 {
        slots |= system::EXMEMCNT_GBA_SLOT_ARM7;
    }
    if features & DLDI_FEATURE_SLOT_NDS != 0 {
        slots |= system::EXMEMCNT_NDS_SLOT_ARM7;
    }
    let mirror = shared_field!(TRANSFER, exmemcnt_mirror);
    mirror.write(mirror.read() | slots as u16);
}

fn call_status(addr: u32) -> Result<(), Error> {
    let _lock = DRIVER.lock();
    // SAFETY: the address comes from the header of the loaded driver, whose format has a function
    // of this type there.
    #[allow(unsafe_code)]
    check(unsafe { transmute::<usize, StatusFn>(addr as usize)() })
}

pub fn init() {
    if is_dsi_mode() {
        let ok = twlblk::init();
        HAS_DSI_DEVICES.with(|h| *h = ok);
    }
    pxi::set_mailbox(Channel::BlkDev, &REQUESTS);
    // The handle is not needed, because the thread never ends.
    drop(
        thread::spawn(&STACK, MIN_PRIO - 1, serve).expect("block devices are already initialized"),
    );
}

pub fn is_present(dev: BlkDevice) -> bool {
    match dev {
        BlkDevice::Dldi => driver().and_then(|d| call_status(d.is_inserted)).is_ok(),
        BlkDevice::TwlSdCard => has_dsi_devices() && twlblk::sd_is_inserted(),
        BlkDevice::TwlNand => has_dsi_devices(),
        BlkDevice::TwlNandAes => has_dsi_devices() && twlblk::has_nand_key(),
    }
}

pub fn init_device(dev: BlkDevice) -> Result<(), Error> {
    if dev == BlkDevice::Dldi {
        call_status(driver()?.startup)?;
        shared_field!(TRANSFER, blkdev_sector_count[0]).write(u32::MAX);
        return Ok(());
    }
    check(is_present(dev))?;
    let result = if dev == BlkDevice::TwlSdCard { twlblk::sd_init() } else { twlblk::nand_init() };
    result.map_err(|_| Error)
}

pub fn read_sectors(dev: BlkDevice, first: u32, buffer: &mut [u8]) -> Result<(), Error> {
    let result = match dev {
        BlkDevice::Dldi => {
            let disc = driver()?;
            let count = (buffer.len() / SECTOR) as u32;
            let _lock = DRIVER.lock();
            // SAFETY: as in `call_status`, and the buffer has room for the sectors.
            #[allow(unsafe_code)]
            return check(unsafe {
                transmute::<usize, ReadSectorsFn>(disc.read_sectors as usize)(
                    first,
                    count,
                    buffer.as_mut_ptr(),
                )
            });
        }
        BlkDevice::TwlSdCard => twlblk::sd_read_sectors(first, buffer),
        BlkDevice::TwlNand => twlblk::nand_read_sectors(first, buffer),
        BlkDevice::TwlNandAes => twlblk::nand_read_sectors_aes(first, buffer),
    };
    result.map_err(|_| Error)
}

pub fn write_sectors(dev: BlkDevice, first: u32, buffer: &[u8]) -> Result<(), Error> {
    let result = match dev {
        BlkDevice::Dldi => {
            let disc = driver()?;
            let count = (buffer.len() / SECTOR) as u32;
            let _lock = DRIVER.lock();
            // SAFETY: as in `call_status`, and the driver only reads the sectors from the buffer.
            #[allow(unsafe_code)]
            return check(unsafe {
                transmute::<usize, WriteSectorsFn>(disc.write_sectors as usize)(
                    first,
                    count,
                    buffer.as_ptr(),
                )
            });
        }
        BlkDevice::TwlSdCard => twlblk::sd_write_sectors(first, buffer),
        BlkDevice::TwlNand => twlblk::nand_write_sectors(first, buffer),
        BlkDevice::TwlNandAes => twlblk::nand_write_sectors_aes(first, buffer),
    };
    result.map_err(|_| Error)
}

/// Whether a buffer of the ARM9 lies in main RAM.
fn is_main_ram(addr: u32, size: u32) -> bool {
    addr >= MM_MAINRAM && size <= MM_DTCM - MM_MAINRAM && addr <= MM_DTCM - size
}

fn serve() -> i32 {
    loop {
        let ok = serve_request(BlkDevMsg(REQUESTS.recv())).is_ok();
        pxi::reply(Channel::BlkDev, ok.into());
    }
}

#[cold]
#[inline(never)]
fn serve_request(message: BlkDevMsg) -> Result<(), Error> {
    let kind = message.kind().ok_or(Error)?;
    let dev = BlkDevice::from_raw(message.immediate()).ok_or(Error);
    match kind {
        BlkDevMsgType::IsPresent => check(is_present(dev?)),
        BlkDevMsgType::Init => init_device(dev?),
        BlkDevMsgType::ReadSectors | BlkDevMsgType::WriteSectors => {
            let [addr, first, count] = core::array::from_fn(|_| REQUESTS.recv());
            let size = count.checked_mul(BLK_SECTOR_SZ).ok_or(Error)?;
            check(is_main_ram(addr, size))?;
            let (addr, size) = (addr as usize, size as usize);
            if kind == BlkDevMsgType::ReadSectors {
                // SAFETY: the ARM9 keeps the buffer borrowed until it gets the reply.
                #[allow(unsafe_code)]
                let buffer = unsafe { slice::from_raw_parts_mut(addr as *mut u8, size) };
                read_sectors(dev?, first, buffer)
            } else {
                // SAFETY: as above.
                #[allow(unsafe_code)]
                let buffer = unsafe { slice::from_raw_parts(addr as *const u8, size) };
                write_sectors(dev?, first, buffer)
            }
        }
        BlkDevMsgType::DumpDldi => {
            let addr = REQUESTS.recv();
            let driver = (*DRIVER.lock()).ok_or(Error)?;
            check(is_main_ram(addr, driver.size) && addr.is_multiple_of(4))?;
            // SAFETY: the ARM9 passes a buffer for the largest driver and keeps it borrowed until
            // it gets the reply.
            #[allow(unsafe_code)]
            unsafe {
                core::ptr::copy(
                    driver.addr as usize as *const u32,
                    addr as usize as *mut u32,
                    driver.size as usize / 4,
                );
            }
            Ok(())
        }
        BlkDevMsgType::Removed | BlkDevMsgType::Inserted => Err(Error),
    }
}
