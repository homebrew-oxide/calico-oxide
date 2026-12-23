// SPDX-License-Identifier: ZPL-2.1
//! Looks for a launch request, plays a tone, reads from every storage device, and looks for wireless
//! networks. Every result is a line on the debug port of an emulator, and the main screen turns
//! green, or red if something is wrong.

#![no_std]
#![no_main]

use calico::{
    IrqCell,
    abi::{
        blk::{BLK_SECTOR_SZ, BlkDevice},
        sound::{SoundDuty, sound_timer_from_hz},
    },
    blk,
    debug::EmulatorOutput,
    dev::wlan::WLAN_MAX_BSS_ENTRIES,
    hw::mem::CacheAligned,
    mm::MM_PALRAM,
    pm,
    regs::REG_DISPCNT_A,
    sound, system, thread, tlnc,
    wlmgr::{self, Event, ScanTable, WlMgrMode, WlMgrState, WlanBssDesc, WlanBssScanFilter},
};
use core::fmt::Write;

calico::entry!(main);

/// Shows the backdrop color of an engine without any layers.
const DISPCNT_GRAPHICS: u32 = 1 << 16;
const BLUE: u16 = 0x7c00;
const GREEN: u16 = 0x03e0;
const RED: u16 = 0x001f;

const TONE_CHANNEL: u32 = sound::FIRST_PSG_CHANNEL;

/// Table of a finished scan, and the number of networks in it.
static SCAN: IrqCell<Option<(&'static mut ScanTable, usize)>> = IrqCell::new(None);

fn set_backdrop(color: u16) {
    // SAFETY: palette memory is there while the engine has power, and nothing else uses it.
    unsafe { (MM_PALRAM as usize as *mut u16).write_volatile(color) };
}

fn check_sound() -> bool {
    sound::init();
    let timer = sound_timer_from_hz(8 * 440) as u16;
    sound::prepare_psg(TONE_CHANNEL, true, 0x200, 64, timer, SoundDuty::Percent50);
    thread::sleep_us(100_000);
    let active = sound::active_channels();
    sound::stop(1 << TONE_CHANNEL, 0);
    let _ = writeln!(EmulatorOutput, "sound: active channels {active:#06x}");
    active == 1 << TONE_CHANNEL
}

/// Reads the first sector of everything that is there. A console in DS mode only has the storage of
/// a flash card.
fn check_storage() -> bool {
    blk::init();
    let mut ok = true;
    for (dev, name) in [
        (BlkDevice::Dldi, "flash card"),
        (BlkDevice::TwlSdCard, "SD card"),
        (BlkDevice::TwlNand, "internal memory"),
        (BlkDevice::TwlNandAes, "decrypted internal memory"),
    ] {
        let is_present = blk::is_present(dev);
        let mut sector = CacheAligned([0; BLK_SECTOR_SZ as usize]);
        let result =
            blk::init_device(dev).and_then(|()| blk::read_sectors(dev, 0, &mut sector.0[..]));
        ok &= result.is_ok() == is_present;
        ok &= !is_present || dev == BlkDevice::Dldi || system::is_dsi_mode();
        let _ = writeln!(EmulatorOutput, "storage: {name} present: {is_present}, read: {result:?}");
    }
    ok
}

/// Launch requests only exist on DSi.
fn check_launch_request() -> bool {
    let is_there = tlnc::data().is_some();
    let _ = writeln!(EmulatorOutput, "launch request: {is_there}");
    system::is_dsi_mode() || !is_there
}

/// Waits for up to ten seconds.
fn wait_until(done: impl Fn() -> bool) -> bool {
    (0..1000).any(|_| {
        thread::sleep_us(10_000);
        done()
    })
}

fn check_wireless() -> bool {
    static mut TABLE: ScanTable = CacheAligned([WlanBssDesc::EMPTY; WLAN_MAX_BSS_ENTRIES]);
    // SAFETY: this function runs only once.
    let mut table = unsafe { &mut *&raw mut TABLE };

    wlmgr::set_event_handler(Some(&|event| match event {
        Event::ScanComplete { table, count } => SCAN.with(|s| *s = Some((table, count))),
        Event::CommandFailed(command) => {
            let _ = writeln!(EmulatorOutput, "wireless: {command:?} failed");
        }
        _ => {}
    }));
    wlmgr::init_default().unwrap();
    wlmgr::start(WlMgrMode::Infrastructure);
    let is_idle = || wait_until(|| wlmgr::state() == WlMgrState::Idle);
    is_idle();
    let _ = writeln!(EmulatorOutput, "wireless: state {:?}", wlmgr::state());
    let mut networks = None;
    // One scan can miss an access point.
    for _ in 0..3 {
        if !is_idle() || wlmgr::start_scan(table, &WlanBssScanFilter::default()).is_err() {
            break;
        }
        wait_until(|| SCAN.with(|s| s.is_some()));
        let Some((used, count)) = SCAN.with(|s| s.take()) else { break };
        networks = Some(count);
        if count > 0 {
            break;
        }
        table = used;
    }
    let _ = writeln!(EmulatorOutput, "wireless: networks {networks:?}");
    wlmgr::stop();
    networks.is_some() && wait_until(|| wlmgr::state() == WlMgrState::Stopped)
}

fn main() {
    set_backdrop(BLUE);
    REG_DISPCNT_A.write(DISPCNT_GRAPHICS);

    // Every check runs, also after one that failed.
    let ok = check_launch_request() & check_sound() & check_storage() & check_wireless();
    set_backdrop(if ok { GREEN } else { RED });
    let _ = writeln!(EmulatorOutput, "servers: {}", if ok { "ok" } else { "failed" });

    while pm::main_loop() {
        thread::wait_vblank();
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    let _ = writeln!(EmulatorOutput, "ARM9 {info}");
    set_backdrop(RED);
    loop {
        calico::cp15::wait_for_irq();
    }
}
