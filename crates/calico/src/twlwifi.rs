// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Connects to access points with the wireless hardware of the DSi.
//!
//! It supports open networks, WEP and WPA2 with AES.

use crate::{
    gpio::{self, GpioWlModule},
    i2c::{self, I2cDevice},
    mcu::McuRegister,
    netbuf::{NetBuf, NetBufPool, NetEtherType, NetMacHdr, Packet, PacketAllocator, PacketHeap},
    ntrwifi::BssTable,
    sync::{Mailbox, Mutex},
    system,
    thread::{self, JoinHandle, MAIN_PRIO, SpawnError, Stack, WaitQueue},
    tick,
    tmio::{SDIO, Tmio},
};
use calico_abi::irq::arm7::IRQ2_TMIO1;
use calico_dev::{
    ar6k::*,
    sdio::Card,
    tmio,
    wire::Wire,
    wlan::*,
    wpa::{self, NewKey, Supplicant, WPA_AES_BLOCK_LEN},
};
use calico_hw::{
    bios,
    cell::IrqCell,
    cpu::IrqGuard,
    irq,
    mem::{APP_NDS_HEADER, APP_TWL_HEADER, EXTRA_INFO},
    regs::REG_VCOUNT,
    shared_field,
};
use calico_sched::Match;

pub use calico_dev::ar6k::{Error as ChipError, TX_HEADROOM};

/// Receives the table and the number of networks.
#[doc(alias = "TwlWifiScanCompleteFn")]
pub type ScanCallback = fn(BssTable, usize);

/// Receives whether the console joined the network. This also reports the end of a connection.
/// Then, the number is a reason code of 802.11.
#[doc(alias = "TwlWifiAssocFn")]
pub type AssocCallback = fn(bool, u16);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// The program has no access to the hardware, or it is already in use.
    Unavailable,
    /// The chip does not answer like an SDIO card.
    Card(tmio::Error),
    Chip(ChipError),
    Thread(SpawnError),
    /// A scan is still running.
    Scanning,
    /// There is no channel to scan, or the SSID is too long.
    InvalidFilter,
    /// The network needs a key.
    MissingKey,
}

impl From<ChipError> for Error {
    fn from(error: ChipError) -> Self {
        Self::Chip(error)
    }
}

#[derive(Clone, Copy, Debug)]
struct ChipSystem;

type Chip = Device<ChipSystem>;

static CREDITS: IrqCell<u32> = IrqCell::new(0);
static CREDIT_WAITERS: WaitQueue = WaitQueue::new();

impl PacketAllocator for ChipSystem {
    type Packet = NetBuf;

    fn alloc(&self, headroom: usize, len: usize, pool: NetBufPool) -> Option<NetBuf> {
        PacketHeap.alloc(headroom, len, pool)
    }
}

impl System for ChipSystem {
    type Host = Tmio;

    fn host(&self) -> &Tmio {
        &SDIO
    }

    fn take_credits(&self, needed: u32) -> u32 {
        let _guard = IrqGuard::new();
        loop {
            let left = CREDITS.with(|credits| {
                let left = credits.checked_sub(needed)?;
                *credits = left;
                Some(left)
            });
            match left {
                Some(left) => return left,
                None => CREDIT_WAITERS.block(0),
            };
        }
    }

    fn add_credits(&self, new: u32) {
        CREDITS.with(|credits| *credits += new);
        CREDIT_WAITERS.unblock_all(Match::Value(0));
    }

    fn set_credits(&self, new: u32) {
        CREDITS.with(|credits| *credits = new);
    }
}

struct Scan {
    table: BssTable,
    count: usize,
    bssid: Option<[u8; 6]>,
    callback: ScanCallback,
}

struct State {
    chip: Option<Chip>,
    threads: Option<[JoinHandle; 2]>,
    mac: Option<[u8; 6]>,
    channels: Option<u32>,
    scan: Option<Scan>,
    assoc: Option<AssocCallback>,
    /// The connection is only complete with the group key.
    needs_group_key: bool,
    receive: fn(NetBuf),
}

/// No thread sends a command to the chip while it holds this.
static STATE: Mutex<State> = Mutex::new(State {
    chip: None,
    threads: None,
    mac: None,
    channels: None,
    scan: None,
    assoc: None,
    needs_group_key: false,
    receive: drop,
});

const MAIL_EXIT: u32 = 0;
const MAIL_WORK: u32 = 1;

static IRQ_STACK: Stack<2048> = Stack::new();
static IRQ_MAIL: Mailbox<1> = Mailbox::new();
static RECEIVER: Mutex<Receiver> = Mutex::new(Receiver::new());

static WPA_STACK: Stack<2048> = Stack::new();
static WPA_MAIL: Mailbox<1> = Mailbox::new();
static WPA_PACKET: IrqCell<Option<NetBuf>> = IrqCell::new(None);
static SUPPLICANT: Mutex<Supplicant> = Mutex::new(Supplicant::new());
/// Element of the association request, and its size.
static WPA_ELEMENT: Mutex<([u8; 2 + 255], usize)> = Mutex::new(([0; _], 0));

fn chip() -> Result<Chip, Error> {
    STATE.lock().chip.ok_or(Error::Unavailable)
}

fn send_exit(mailbox: &Mailbox<1>) {
    while !mailbox.try_send(MAIL_EXIT) {
        thread::sleep_us(1000);
    }
}

/// Handles what the chip reports.
struct Reporter {
    chip: Chip,
}

impl Events<NetBuf> for Reporter {
    fn ready(&mut self, mac: [u8; 6]) {
        STATE.lock().mac = Some(mac);
    }

    fn channel_list(&mut self, mask: u32) {
        STATE.lock().channels = Some(mask);
    }

    fn bss_info(&mut self, info: &Ar6kWmiBssInfoHdr, body: &[u8]) {
        let mut state = STATE.lock();
        let Some(scan) = &mut state.scan else { return };
        if scan.bssid.is_some_and(|bssid| bssid != info.bssid) {
            return;
        }
        let Some((desc, _)) = wlan_parse_beacon(body) else { return };
        let rssi = info.snr.max(0) as u8;
        let entry = wlan_find_or_add_bss(&mut scan.table[..], &mut scan.count, &info.bssid, rssi);
        if let Some(entry) = entry {
            let channel = wlan_freq_to_channel(info.channel_mhz.into()) as u8;
            *entry = WlanBssDesc { bssid: info.bssid, rssi, channel, ..desc };
        }
    }

    fn scan_complete(&mut self, _status: i32) {
        let scan = STATE.lock().scan.take();
        if let Some(scan) = scan {
            (scan.callback)(scan.table, scan.count);
        }
    }

    fn connected(&mut self, info: &Ar6kWmiEvtConnected, assoc_info: &[u8]) {
        let element = info.assoc_request_elements(assoc_info).and_then(wlan_find_rsn_or_wpa_ie);
        {
            let mut stored = WPA_ELEMENT.lock();
            let element = element.unwrap_or(&[]);
            stored.0[..element.len()].copy_from_slice(element);
            stored.1 = element.len();
        }
        let callback = {
            let state = STATE.lock();
            state.assoc.filter(|_| !state.needs_group_key)
        };
        if let Some(callback) = callback {
            callback(true, 0);
        }
    }

    fn disconnected(&mut self, info: &Ar6kWmiEvtDisconnected) {
        /// The driver asked for it.
        const REASON_COMMAND: u8 = 3;

        // The chip goes on trying to connect until it gets this command.
        if info.reason != REASON_COMMAND && self.chip.disconnect().is_err() {
            return;
        }
        let callback = STATE.lock().assoc.take();
        if let Some(callback) = callback {
            callback(false, info.reason_ieee);
        }
    }

    fn receive(&mut self, packet: NetBuf) {
        let is_eapol = NetMacHdr::read(packet.data())
            .is_some_and(|mac| mac.len_or_ethertype.0 == NetEtherType::Eapol as u16);
        if !is_eapol {
            let receive = STATE.lock().receive;
            receive(packet);
            return;
        }
        // While the other thread is busy, further packets are dropped.
        let rejected = WPA_PACKET.with(|slot| match slot {
            Some(_) => Some(packet),
            None => slot.replace(packet),
        });
        if rejected.is_none() {
            WPA_MAIL.try_send(MAIL_WORK);
        }
    }
}

fn serve_irqs(chip: Chip) -> i32 {
    let mut receiver = RECEIVER.lock();
    *receiver = Receiver::new();
    SDIO.set_card_irq_handler(Some(|| {
        IRQ_MAIL.try_send(MAIL_WORK);
    }));
    let mut reporter = Reporter { chip };
    while IRQ_MAIL.recv() != MAIL_EXIT {
        // After an error, the chip stays silent.
        if receiver.handle_irq(&chip, &mut reporter).is_ok() {
            SDIO.ack_card_irq();
        }
    }
    let _ = chip.shut_down();
    SDIO.set_card_irq_handler(None);
    0
}

struct WpaLink {
    chip: Chip,
}

impl wpa::Link for WpaLink {
    type Packet = NetBuf;

    fn alloc(&mut self, len: usize) -> Option<NetBuf> {
        NetBuf::alloc(TX_HEADROOM + NetMacHdr::SIZE, len, NetBufPool::Tx)
    }

    fn send(&mut self, mut packet: NetBuf) {
        // The access point asks again if it gets no answer.
        let _ = self.chip.send(&mut packet);
    }

    fn install_key(&mut self, new: &NewKey) {
        let is_tkip = usize::from(new.len) > WPA_AES_BLOCK_LEN;
        let kind = if is_tkip { Ar6kWmiCipherType::Tkip } else { Ar6kWmiCipherType::Aes };
        let mut key = Ar6kWmiCipherKey {
            index: new.slot,
            kind: kind as u8,
            usage: if new.is_group {
                AR6K_WMI_CIPHER_USAGE_GROUP
            } else {
                AR6K_WMI_CIPHER_USAGE_PAIRWISE
            },
            length: new.len,
            op_ctrl: AR6K_WMI_KEY_OP_INIT_TSC | AR6K_WMI_KEY_OP_INIT_RSC,
            ..Default::default()
        };
        key.key[..16].copy_from_slice(&new.key.main);
        if is_tkip {
            key.key[16..24].copy_from_slice(&new.key.rx);
            key.key[24..].copy_from_slice(&new.key.tx);
        }
        if new.is_group {
            key.rsc = new.rsc;
        }
        // If this fails, no data gets through and the access point ends the connection.
        let _ = self.chip.synchronize();
        let _ = self.chip.add_cipher_key(&key);
        let _ = self.chip.synchronize();

        if new.is_group {
            let callback = {
                let mut state = STATE.lock();
                let is_waiting = state.assoc.is_some() && state.needs_group_key;
                state.needs_group_key &= !is_waiting;
                state.assoc.filter(|_| is_waiting)
            };
            if let Some(callback) = callback {
                callback(true, 0);
            }
        }
    }

    fn nonce(&mut self) -> wpa::Nonce {
        let mac = shared_field!(EXTRA_INFO, wlmgr_macaddr).read();
        let [m0, m1, m2, m3, m4, m5] = mac.map(u32::from);
        let mut data = [
            m0 | m1 << 8 | m2 << 16 | m3 << 24,
            m4 | m5 << 8 | u32::from(REG_VCOUNT.read()) << 16,
            shared_field!(APP_NDS_HEADER, arm9_size).read(),
            shared_field!(APP_NDS_HEADER, arm7_size).read(),
            shared_field!(APP_TWL_HEADER, arm9i_size).read(),
            shared_field!(APP_TWL_HEADER, arm7i_size).read(),
            system::unix_time(),
            tick::count() as u32,
        ];
        let digest = |data: &[u32; 8]| {
            let mut bytes = [0; 32];
            for (out, word) in bytes.as_chunks_mut().0.iter_mut().zip(data) {
                *out = word.to_le_bytes();
            }
            bios::sha1(&bytes)
        };
        let inner = digest(&data);
        for (i, word) in data.iter_mut().enumerate() {
            *word ^= u32::decode(&inner[4 * (i % 2)..]);
        }
        let outer = digest(&data);

        let mut nonce: wpa::Nonce = [0; _];
        let (start, end) = nonce.split_at_mut(outer.len());
        start.copy_from_slice(&outer);
        end.copy_from_slice(&inner[inner.len() - end.len()..]);
        nonce
    }
}

#[doc(alias = "wpaSupplicantThreadMain")]
fn serve_wpa(chip: Chip) -> i32 {
    let mut link = WpaLink { chip };
    while WPA_MAIL.recv() != MAIL_EXIT {
        let Some(mut packet) = WPA_PACKET.with(Option::take) else { continue };
        let mut supplicant = SUPPLICANT.lock();
        {
            let element = WPA_ELEMENT.lock();
            supplicant.set_information_element(&element.0[..element.1]);
        }
        // Frames that make no sense have no effect.
        let _ = supplicant.receive(&mut link, packet.data_mut());
    }
    0
}

/// Powers the chip. It keeps the firmware that the system loaded only if it already had power.
fn power_on() -> Result<(), i2c::NoAnswer> {
    const WIFI_POWER: u8 = 1 << 4;

    let mut bus = i2c::lock();
    let reg = McuRegister::WifiLed as u8;
    let value = bus.read(I2cDevice::MCU, reg)?;
    if value & WIFI_POWER == 0 {
        bus.write(I2cDevice::MCU, reg, value | WIFI_POWER)?;
        drop(bus);
        thread::sleep_us(1000);
    }
    Ok(())
}

fn stop_threads(threads: impl IntoIterator<Item = (JoinHandle, &'static Mailbox<1>)>) {
    for (thread, mailbox) in threads {
        send_exit(mailbox);
        thread.join();
    }
}

/// Turns the hardware on. `receive` gets all Ethernet frames, in the thread of the driver.
///
/// The system has to load the firmware of the chip before it starts the program.
#[doc(alias = "twlwifiInit")]
pub fn init(receive: fn(NetBuf)) -> Result<(), Error> {
    if !system::is_dsi_mode() || STATE.lock().chip.is_some() {
        return Err(Error::Unavailable);
    }
    gpio::select_wireless(GpioWlModule::Atheros);
    power_on().map_err(|_| Error::Unavailable)?;
    if !SDIO.init() {
        return Err(Error::Unavailable);
    }
    let result = init_chip(receive);
    if result.is_err() {
        irq::second::disable(IRQ2_TMIO1);
    }
    result
}

fn init_chip(receive: fn(NetBuf)) -> Result<(), Error> {
    let card = Card::init(&SDIO, 0).map_err(Error::Card)?;
    let chip = Chip::init(ChipSystem, card)?;

    {
        let mut state = STATE.lock();
        state.mac = None;
        state.channels = None;
        state.receive = receive;
    }
    let irq_thread =
        thread::spawn(&IRQ_STACK, 0x11, move || serve_irqs(chip)).map_err(Error::Thread)?;
    let result = chip
        .startup(|| STATE.lock().mac.is_some(), || STATE.lock().channels.is_some())
        .map_err(Error::Chip)
        .and_then(|()| {
            thread::spawn(&WPA_STACK, MAIN_PRIO + 0x10, move || serve_wpa(chip))
                .map_err(Error::Thread)
        });
    let wpa_thread = match result {
        Ok(thread) => thread,
        Err(error) => {
            stop_threads([(irq_thread, &IRQ_MAIL)]);
            return Err(error);
        }
    };

    let mut state = STATE.lock();
    state.chip = Some(chip);
    state.threads = Some([wpa_thread, irq_thread]);
    shared_field!(EXTRA_INFO, wlmgr_macaddr).write(state.mac.unwrap_or_default());
    shared_field!(EXTRA_INFO, wlmgr_channel_mask).write(state.channels.unwrap_or(0) as u16);
    shared_field!(EXTRA_INFO, wlmgr_hdr_headroom_sz).write(TX_HEADROOM as u8);
    Ok(())
}

/// Leaves the network and stops the driver.
#[doc(alias = "twlwifiExit")]
pub fn exit() {
    let Ok(chip) = chip() else { return };
    let _ = disassociate();
    let threads = STATE.lock().threads.take();
    if let Some([wpa_thread, irq_thread]) = threads {
        stop_threads([(wpa_thread, &WPA_MAIL)]);
        let _ = chip.host_exit_notify();
        stop_threads([(irq_thread, &IRQ_MAIL)]);
    }
    irq::second::disable(IRQ2_TMIO1);
    drop(WPA_PACKET.with(Option::take));
    let mut state = STATE.lock();
    state.chip = None;
    state.scan = None;
    state.assoc = None;
}

const SCAN_PARAMS: Ar6kWmiScanParams = Ar6kWmiScanParams {
    fg_start_period_secs: u16::MAX,
    fg_end_period_secs: u16::MAX,
    bg_period_secs: u16::MAX,
    maxact_chdwell_time_ms: 200,
    pas_chdwell_time_ms: 200,
    short_scan_ratio: 0,
    scan_ctrl_flags: AR6K_WMI_SCAN_CONNECT,
    minact_chdwell_time_ms: 200,
    _pad: 0,
    max_dfsch_act_time_ms: 0,
};

#[doc(alias = "twlwifiIsScanning")]
pub fn is_scanning() -> bool {
    STATE.lock().scan.is_some()
}

#[doc(alias = "twlwifiStartScan")]
pub fn start_scan(
    table: BssTable,
    filter: &WlanBssScanFilter,
    callback: ScanCallback,
) -> Result<(), Error> {
    let chip = chip()?;
    if is_scanning() {
        return Err(Error::Scanning);
    }
    let channels = STATE.lock().channels.unwrap_or(0) & filter.channel_mask;
    let ssid = filter.ssid().ok_or(Error::InvalidFilter)?;
    if channels == 0 {
        return Err(Error::InvalidFilter);
    }

    let is_active = !ssid.is_empty();
    let mut probed = Ar6kWmiProbedSsid::default();
    if is_active {
        probed.mode = Ar6kWmiSsidProbeMode::Specific as u8;
        probed.ssid_len = ssid.len() as u8;
        probed.ssid[..ssid.len()].copy_from_slice(ssid);
    }
    chip.set_probed_ssid(&probed)?;
    chip.set_channel_params(0, channels)?;

    // Networks answer quickly when they are asked.
    let dwell_time_ms = if is_active { 30 } else { 105 };
    chip.set_scan_params(&Ar6kWmiScanParams {
        maxact_chdwell_time_ms: dwell_time_ms,
        pas_chdwell_time_ms: dwell_time_ms,
        minact_chdwell_time_ms: dwell_time_ms,
        scan_ctrl_flags: AR6K_WMI_SCAN_CONNECT | if is_active { AR6K_WMI_SCAN_ACTIVE } else { 0 },
        ..SCAN_PARAMS
    })?;
    let bss_filter = if is_active { Ar6kWmiBssFilter::ProbedSsid } else { Ar6kWmiBssFilter::All };
    chip.set_bss_filter(bss_filter, 0)?;

    let bssid = Some(filter.target_bssid).filter(|bssid| *bssid != MAC_BROADCAST);
    STATE.lock().scan = Some(Scan { table, count: 0, bssid, callback });
    if let Err(error) = chip.start_scan(Ar6kWmiScanType::Long, 20) {
        STATE.lock().scan = None;
        return Err(error.into());
    }
    Ok(())
}

/// Connects to a network. The result comes to the callback. Only open networks need no key.
#[doc(alias = "twlwifiAssociate")]
pub fn associate(
    bss: &WlanBssDesc,
    auth: Option<&WlanAuthData>,
    callback: AssocCallback,
) -> Result<(), Error> {
    let chip = chip()?;
    let kind = bss.auth_type().unwrap_or(WlanBssAuthType::Open);
    let key = match auth {
        Some(auth) => *auth,
        None if kind == WlanBssAuthType::Open => WlanAuthData::default(),
        None => return Err(Error::MissingKey),
    };

    chip.set_bss_filter(Ar6kWmiBssFilter::None, 0)?;
    chip.set_probed_ssid(&Ar6kWmiProbedSsid::default())?;
    chip.set_scan_params(&Ar6kWmiScanParams {
        scan_ctrl_flags: AR6K_WMI_SCAN_CONNECT | AR6K_WMI_SCAN_ACTIVE | AR6K_WMI_SCAN_ROAM,
        ..SCAN_PARAMS
    })?;
    chip.set_channel_params(0, 0)?;
    chip.set_bit_rate(Ar6kWmiBitRate::Auto, Ar6kWmiBitRate::Mbps1, Ar6kWmiBitRate::Mbps1)?;
    // The frame that asks for packets after power saving.
    let ps_poll = (WlanFrameType::Control as u8) << 2;
    chip.set_frame_rate(ps_poll, WlanCtrlType::PsPoll as u8, !(1 << Ar6kWmiBitRate::Mbps11 as u8))?;
    let _ = chip.synchronize();
    chip.set_power_mode(Ar6kWmiPowerMode::MaxPerformance)?;
    let _ = chip.synchronize();
    chip.create_pstream(&Ar6kWmiPstreamConfig {
        min_service_int_msec: 20,
        max_service_int_msec: 20,
        inactivity_int_msec: 9_999_999,
        suspension_int_msec: u32::MAX,
        srv_start_time: 0,
        min_data_rate_bps: 83_200,
        mean_data_rate_bps: 83_200,
        peak_data_rate_bps: 83_200,
        max_burst_size: 0,
        delay_bound: 0,
        min_phy_rate_bps: 6_000_000,
        sba: 0x2000,
        medium_time: 0,
        nominal_msdu: 0x80d0,
        max_msdu: 0xd0,
        traffic_class: 0,
        traffic_dir: Ar6kWmiTrafficDir::Bidir as u8,
        rx_queue_num: 0xff,
        traffic_type: Ar6kWmiTrafficType::Periodic as u8,
        voice_ps_cap: Ar6kWmiVoicePSCap::DisableForThisAc as u8,
        tsid: 5,
        user_prio: 0,
    })?;
    chip.set_wsc_status(false)?;
    chip.set_disc_timeout(2)?;

    let mut params = Ar6kWmiConnectParams {
        network_type: Ar6kWmiNetworkType::Infrastructure as u8,
        auth_mode_ieee: Ar6kWmiAuthModeIeee::Open as u8,
        auth_mode: Ar6kWmiAuthMode::Open as u8,
        pairwise_cipher_type: Ar6kWmiCipherType::None as u8,
        group_cipher_type: Ar6kWmiCipherType::None as u8,
        ssid_len: bss.ssid().len() as u8,
        channel_mhz: wlan_channel_to_freq(bss.channel.into()) as u16,
        bssid: bss.bssid,
        ..Default::default()
    };
    params.ssid[..bss.ssid().len()].copy_from_slice(bss.ssid());

    let mut needs_group_key = false;
    if let Some(len) = kind.wep_key_len() {
        install_wep_keys(&chip, &key.0[..len])?;
        params.auth_mode_ieee = Ar6kWmiAuthModeIeee::Shared as u8;
        params.pairwise_cipher_type = Ar6kWmiCipherType::Wep as u8;
        params.pairwise_key_len = len as u8;
        params.group_cipher_type = Ar6kWmiCipherType::Wep as u8;
        params.group_key_len = len as u8;
    } else if kind != WlanBssAuthType::Open {
        let (mode, cipher) = match kind {
            WlanBssAuthType::WpaPskTkip => (Ar6kWmiAuthMode::WpaPsk, Ar6kWmiCipherType::Tkip),
            WlanBssAuthType::Wpa2PskTkip => (Ar6kWmiAuthMode::Wpa2Psk, Ar6kWmiCipherType::Tkip),
            WlanBssAuthType::WpaPskAes => (Ar6kWmiAuthMode::WpaPsk, Ar6kWmiCipherType::Aes),
            _ => (Ar6kWmiAuthMode::Wpa2Psk, Ar6kWmiCipherType::Aes),
        };
        params.auth_mode = mode as u8;
        params.pairwise_cipher_type = cipher as u8;
        params.group_cipher_type = cipher as u8;
        needs_group_key = true;
        SUPPLICANT.lock().reset(&key.0);
    }
    {
        let mut state = STATE.lock();
        state.needs_group_key = needs_group_key;
        state.assoc = Some(callback);
    }
    chip.set_keep_alive(0)?;
    Ok(chip.connect(&params)?)
}

/// Installs the key in the first slot and fills the others.
fn install_wep_keys(chip: &Chip, bytes: &[u8]) -> Result<(), ChipError> {
    let mut key = Ar6kWmiCipherKey {
        kind: Ar6kWmiCipherType::Wep as u8,
        usage: AR6K_WMI_CIPHER_USAGE_GROUP | AR6K_WMI_CIPHER_USAGE_TX,
        length: bytes.len() as u8,
        op_ctrl: AR6K_WMI_KEY_OP_INIT_TSC | AR6K_WMI_KEY_OP_INIT_RSC,
        ..Default::default()
    };
    key.key[..bytes.len()].copy_from_slice(bytes);
    chip.add_cipher_key(&key)?;
    key.usage = AR6K_WMI_CIPHER_USAGE_GROUP;
    key.key = [0; _];
    for index in 1..4 {
        key.index = index;
        chip.add_cipher_key(&key)?;
    }
    Ok(())
}

/// Leaves the network. The callback of [`associate`] reports the end.
#[doc(alias = "twlwifiDisassociate")]
pub fn disassociate() -> Result<(), Error> {
    let chip = chip()?;
    chip.set_scan_params(&SCAN_PARAMS)?;
    chip.set_power_mode(Ar6kWmiPowerMode::Recommended)?;
    Ok(chip.disconnect()?)
}

/// Sends an Ethernet frame. It needs [`TX_HEADROOM`].
#[doc(alias = "twlwifiTx")]
pub fn tx(mut packet: NetBuf) -> Result<(), Error> {
    Ok(chip()?.send(&mut packet)?)
}
