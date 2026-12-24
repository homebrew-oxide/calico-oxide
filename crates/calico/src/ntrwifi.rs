// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Connects to access points with the [wireless hardware of the DS](crate::mwl).
//!
//! It supports open networks and WEP at up to 2 Mbps.

use crate::{
    gpio::{self, GpioWlModule},
    mwl::{self, *},
    netbuf::{NetBuf, NetLlcSnapHdr, NetMacHdr},
    pm::{self, PmLedMode},
    sync::Mutex,
    system, thread,
};
use calico_abi::pm::arm7::POWCNT_WL_MITSUMI;
use calico_dev::{wire::Wire, wlan::*};
use calico_hw::{mem::EXTRA_INFO, regs::REG_EXMEMCNT2, shared_field};

/// Size of a [`BssTable`].
pub const TABLE_LEN: usize = WLAN_MAX_BSS_ENTRIES;

/// Networks that a scan finds. The driver keeps the table until it is done.
pub type BssTable = &'static mut [WlanBssDesc; TABLE_LEN];

/// Receives the table and the number of networks.
#[doc(alias = "NtrWifiScanCompleteFn")]
pub type ScanCallback = fn(BssTable, usize);

/// Receives whether the console joined the network. This also reports the end of a connection.
/// Then, the number is a reason code of 802.11.
#[doc(alias = "NtrWifiAssocFn")]
pub type AssocCallback = fn(bool, u16);

/// Bytes that [`tx`] adds in front of an Ethernet frame.
pub const TX_HEADROOM: usize = WlanMacHdr::SIZE + NetLlcSnapHdr::SIZE - NetMacHdr::SIZE;

const AUTH_TIMEOUT_MS: u32 = 1000;
const JOIN_TIMEOUT_MS: u32 = 2000;
const ASSOC_TIMEOUT_MS: u32 = 2000;

/// The access point does not accept stations without support for all of its basic rates.
const STATUS_RATES: u16 = 18;
const STATUS_AUTH_TIMEOUT: u16 = 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    Init(InitError),
    /// The NVRAM of the console is damaged.
    Calib(CalibError),
    Device(mwl::Error),
    /// A scan is still running.
    Scanning,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Init(error) => core::fmt::Display::fmt(error, f),
            Self::Calib(error) => core::fmt::Display::fmt(error, f),
            Self::Device(error) => core::fmt::Display::fmt(error, f),
            Self::Scanning => f.write_str("a scan is still running"),
        }
    }
}

impl core::error::Error for Error {}

impl From<mwl::Error> for Error {
    fn from(error: mwl::Error) -> Self {
        Self::Device(error)
    }
}

struct Scan {
    table: BssTable,
    count: usize,
    callback: ScanCallback,
}

struct State {
    scan: Option<Scan>,
    assoc: Option<AssocCallback>,
    retry_auth: bool,
    fake_cck_rates: bool,
    receive: fn(NetBuf),
}

/// Threads that need this and the device lock the device first.
static STATE: Mutex<State> = Mutex::new(State {
    scan: None,
    assoc: None,
    retry_auth: false,
    fake_cck_rates: false,
    receive: drop,
});

struct Driver;

fn report_assoc(ok: bool, reason: u16) {
    let callback = STATE.lock().assoc;
    if let Some(callback) = callback {
        callback(ok, reason);
    }
}

impl Callbacks<Hardware> for Driver {
    fn bss_info(&self, desc: &WlanBssDesc, _extra: &WlanBssExtra<'_>) {
        if let Some(scan) = &mut STATE.lock().scan
            && let Some(entry) =
                wlan_find_or_add_bss(&mut scan.table[..], &mut scan.count, &desc.bssid, desc.rssi)
        {
            *entry = *desc;
        }
    }

    fn scan_end(&self, dev: &mut Device) -> u32 {
        let scan = STATE.lock().scan.take();
        if let Some(scan) = scan {
            (scan.callback)(scan.table, scan.count);
        }
        dev.stop();
        0
    }

    fn join_end(&self, dev: &mut Device, ok: bool) {
        if !ok || dev.authenticate(AUTH_TIMEOUT_MS).is_err() {
            dev.stop();
            report_assoc(false, 0);
        }
    }

    fn auth_end(&self, dev: &mut Device, status: u16) {
        if status == STATUS_AUTH_TIMEOUT
            && core::mem::take(&mut STATE.lock().retry_auth)
            && dev.authenticate(AUTH_TIMEOUT_MS).is_ok()
        {
            return;
        }
        let fake_cck_rates = STATE.lock().fake_cck_rates;
        if status != 0 || dev.associate(ASSOC_TIMEOUT_MS, fake_cck_rates).is_err() {
            dev.stop();
            report_assoc(false, 0);
        }
    }

    fn assoc_end(&self, dev: &mut Device, status: u16) {
        // Some access points refuse stations that do not list the CCK rates. Others would then use
        // them, and the hardware would not receive anything. So the list is honest at first.
        let retry = {
            let mut state = STATE.lock();
            let retry = status == STATUS_RATES && !state.fake_cck_rates;
            if retry {
                state.retry_auth = true;
                state.fake_cck_rates = true;
            }
            retry
        };
        if retry && dev.authenticate(AUTH_TIMEOUT_MS).is_ok() {
            return;
        }
        if status != 0 {
            dev.stop();
        }
        report_assoc(status == 0, status);
    }

    fn state_lost(&self, dev: &mut Device, _new_status: MwlStatus, reason: u16) {
        dev.stop();
        report_assoc(false, reason);
    }

    fn receive(&self, _dev: &mut Device, mut packet: NetBuf) {
        if wlan_to_dix(&mut packet).is_some() {
            let receive = STATE.lock().receive;
            receive(packet);
        }
    }
}

/// Turns the hardware on. `receive` gets all Ethernet frames, in the thread of the driver.
#[doc(alias = "ntrwifiInit")]
#[cold]
#[inline(never)]
pub fn init(receive: fn(NetBuf)) -> Result<(), Error> {
    mwl::init().map_err(Error::Init)?;
    let mut dev = mwl::device();
    dev.load_calib(|data| pm::read_nvram(data, MWL_CALIB_NVRAM_OFFSET)).map_err(Error::Calib)?;

    if system::is_dsi_mode() {
        gpio::select_wireless(GpioWlModule::Mitsumi);
    }
    pm::set_power_led(PmLedMode::BlinkFast);
    pm::power_on(POWCNT_WL_MITSUMI);
    // Wait states for the wireless hardware.
    REG_EXMEMCNT2.write(0x30);

    dev.wake_up();
    dev.reset();
    dev.set_mode(MwlMode::Infra);
    dev.set_callbacks(&Driver);
    STATE.lock().receive = receive;

    let calib = dev.calib().header();
    shared_field!(EXTRA_INFO, wlmgr_macaddr).write(calib.mac_addr);
    shared_field!(EXTRA_INFO, wlmgr_channel_mask).write(calib.enabled_ch_mask);
    shared_field!(EXTRA_INFO, wlmgr_hdr_headroom_sz).write(TX_HEADROOM as u8);
    Ok(())
}

/// Leaves the network and turns the hardware off.
#[doc(alias = "ntrwifiExit")]
#[cold]
#[inline(never)]
pub fn exit() {
    mwl::device().graceful_stop();
    while mwl::device().status() != MwlStatus::Idle {
        thread::sleep_us(1000);
    }
    mwl::device().shut_down();
    pm::power_off(POWCNT_WL_MITSUMI);
    pm::set_power_led(PmLedMode::Steady);
    STATE.lock().scan = None;
}

#[doc(alias = "ntrwifiStartScan")]
#[cold]
#[inline(never)]
pub fn start_scan(
    table: BssTable,
    filter: &WlanBssScanFilter,
    callback: ScanCallback,
) -> Result<(), Error> {
    let mut dev = mwl::device();
    let mut state = STATE.lock();
    if state.scan.is_some() {
        return Err(Error::Scanning);
    }
    // Networks answer quickly when they are asked.
    dev.scan(filter, if filter.target_ssid_len != 0 { 30 } else { 105 })?;
    state.scan = Some(Scan { table, count: 0, callback });
    Ok(())
}

/// Connects to a network, which should be open or use WEP. The result comes to the callback.
#[doc(alias = "ntrwifiAssociate")]
#[cold]
#[inline(never)]
pub fn associate(
    bss: &WlanBssDesc,
    auth: &WlanAuthData,
    callback: AssocCallback,
) -> Result<(), Error> {
    let kind = bss.auth_type().unwrap_or(WlanBssAuthType::Open);
    let mut dev = mwl::device();
    {
        let mut state = STATE.lock();
        state.assoc = Some(callback);
        state.retry_auth = true;
        state.fake_cck_rates = false;
    }
    dev.set_auth(kind, auth);
    Ok(dev.join_bss(bss, JOIN_TIMEOUT_MS)?)
}

/// Leaves the network. The callback of [`associate`] reports the end.
#[doc(alias = "ntrwifiDisassociate")]
#[cold]
#[inline(never)]
pub fn disassociate() {
    let mut dev = mwl::device();
    if dev.deauthenticate().is_err() {
        dev.stop();
        report_assoc(false, 0);
    }
}

/// Sends an Ethernet frame. It needs [`TX_HEADROOM`], otherwise this returns `false`.
#[doc(alias = "ntrwifiTx")]
pub fn tx(mut packet: NetBuf) -> bool {
    let mut dev = mwl::device();
    let ok = dev.dix_to_wlan(&mut packet).is_some();
    if ok {
        dev.tx(0, packet, 0);
    }
    ok
}
