// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Wireless module interface, the commands and events of the firmware.

use super::{Ar6kHtcFrameHdr, Device, Error, System};
use crate::{
    netbuf::{MacAddr, NetBufPool, NetLlcSnapHdr, NetMacHdr, Packet},
    tmio::Host,
    wire::{Be16, Wire, wire},
    wlan::{wlan_channel_to_freq, wlan_freq_to_channel},
};

pub const AR6K_WMI_PROTOCOL_VER: u32 = 2;

calico_abi::c_enum! {
    pub enum Ar6kWmiCmdId {
        Connect = 1,
        Disconnect = 3,
        Synchronize = 4,
        CreatePstream = 5,
        StartScan = 7,
        SetScanParams = 8,
        SetBssFilter = 9,
        SetProbedSsid = 0xa,
        SetDiscTimeout = 0xd,
        GetChannelList = 0xe,
        SetChannelParams = 0x11,
        SetPowerMode = 0x12,
        AddCipherKey = 0x16,
        TargetErrorReportBitmask = 0x22,
        Extension = 0x2e,
        SetKeepAlive = 0x3d,
        SetWscStatus = 0x41,
        SetHbTimeout = 0x47,
        SetFrameRate = 0x48,
        HostExitNotify = 0x49,
        SetBitRate = 0xf000,
    }
}

calico_abi::c_enum! {
    pub enum Ar6kWmixCmdId {
        DbgLogCfgModule = 0x2009,
    }
}

calico_abi::c_enum! {
    pub enum Ar6kWmiEventId {
        GetChannelListReply = 0xe,
        Ready = 0x1001,
        Connected = 0x1002,
        Disconnected = 0x1003,
        BssInfo = 0x1004,
        ScanComplete = 0x100a,
        Extension = 0x1010,
    }
}

calico_abi::c_enum! {
    pub enum Ar6kWmixEventId {
        DbgLog = 0x3008,
    }
}

pub const AR6K_WMI_ERPT_TARGET_PM_ERR_FAIL: u32 = 1 << 0;
pub const AR6K_WMI_ERPT_TARGET_KEY_NOT_FOUND: u32 = 1 << 1;
pub const AR6K_WMI_ERPT_TARGET_DECRYPTION_ERR: u32 = 1 << 2;
pub const AR6K_WMI_ERPT_TARGET_BMISS: u32 = 1 << 3;
pub const AR6K_WMI_ERPT_PSDISABLE_NODE_JOIN: u32 = 1 << 4;
pub const AR6K_WMI_ERPT_TARGET_COM_ERR: u32 = 1 << 5;
pub const AR6K_WMI_ERPT_TARGET_FATAL_ERR: u32 = 1 << 6;
pub const AR6K_WMI_ERPT_ALL: u32 = 0x7f;

calico_abi::c_enum! {
    pub enum Ar6kWmiPhyMode {
        Mode11A = 1,
        Mode11G = 2,
        Mode11AG = 3,
        Mode11B = 4,
        Mode11GOnly = 5,
    }
}

calico_abi::c_enum! {
    pub enum Ar6kWmiPowerMode {
        Recommended = 1,
        MaxPerformance = 2,
    }
}

calico_abi::c_enum! {
    pub enum Ar6kWmiTrafficDir {
        Uplink = 0,
        Downlink = 1,
        Bidir = 2,
    }
}

calico_abi::c_enum! {
    pub enum Ar6kWmiTrafficType {
        Aperiodic = 0,
        Periodic = 1,
    }
}

calico_abi::c_enum! {
    pub enum Ar6kWmiVoicePSCap {
        DisableForThisAc = 0,
        EnableForThisAc = 1,
        EnableForAllAc = 2,
    }
}

calico_abi::c_enum! {
    pub enum Ar6kWmiNetworkType {
        Infrastructure = 1,
        Adhoc = 2,
        AdhocCreator = 4,
        Opt = 8,
        AccessPoint = 0x10,
    }
}

calico_abi::c_enum! {
    pub enum Ar6kWmiAuthModeIeee {
        Open = 1,
        Shared = 2,
        /// not actually IEEE_AUTH_MODE
        Leap = 4,
    }
}

calico_abi::c_enum! {
    pub enum Ar6kWmiAuthMode {
        Open = 1,
        /// i.e. Enterprise (RADIUS)
        Wpa = 2,
        WpaPsk = 3,
        /// i.e. Enterprise (RADIUS)
        Wpa2 = 4,
        Wpa2Psk = 5,
        /// Related to Cisco/LEAP
        WpaCckm = 6,
        /// As above
        Wpa2Cckm = 7,
    }
}

calico_abi::c_enum! {
    pub enum Ar6kWmiCipherType {
        None = 1,
        Wep = 2,
        Tkip = 3,
        Aes = 4,
        Cckm = 5,
    }
}

pub const AR6K_WMI_CIPHER_USAGE_PAIRWISE: u8 = 0 << 0;
pub const AR6K_WMI_CIPHER_USAGE_GROUP: u8 = 1 << 0;
pub const AR6K_WMI_CIPHER_USAGE_TX: u8 = 1 << 1;

calico_abi::c_enum! {
    pub enum Ar6kWmiScanType {
        Long = 0,
        Short = 1,
    }
}

/// "set if can scan in the Connect cmd" (sic)
pub const AR6K_WMI_SCAN_CONNECT: u8 = 1 << 0;
/// "set if scan for the SSID it is already connected to"
pub const AR6K_WMI_SCAN_CONNECTED: u8 = 1 << 1;
/// active scan (as opposed to passive scan)
pub const AR6K_WMI_SCAN_ACTIVE: u8 = 1 << 2;
/// "enable roam scan when bmiss and lowrssi"
pub const AR6K_WMI_SCAN_ROAM: u8 = 1 << 3;
/// presumably enables bssinfo events
pub const AR6K_WMI_SCAN_REPORT_BSSINFO: u8 = 1 << 4;
/// "if disabled, target doesn't scan after a disconnect event"
pub const AR6K_WMI_SCAN_ENABLE_AUTO: u8 = 1 << 5;
/// "Scan complete event with canceled status will be generated when a scan is prempted before it gets completed"
pub const AR6K_WMI_SCAN_ENABLE_ABORT: u8 = 1 << 6;

calico_abi::c_enum! {
    pub enum Ar6kWmiBssFilter {
        /// "no beacons forwarded"
        None = 0,
        /// "all beacons forwarded"
        All = 1,
        /// "only beacons matching profile"
        Profile = 2,
        /// "all but beacons matching profile"
        AllButProfile = 3,
        /// "only beacons matching current BSS"
        CurrentBss = 4,
        /// "all but beacons matching BSS"
        AllButBss = 5,
        /// "beacons matching probed ssid"
        ProbedSsid = 6,
    }
}

calico_abi::c_enum! {
    pub enum Ar6kWmiSsidProbeMode {
        Disable = 0,
        Specific = 1,
        Any = 2,
    }
}

pub const AR6K_WMI_KEY_OP_INIT_TSC: u8 = 1 << 0;
pub const AR6K_WMI_KEY_OP_INIT_RSC: u8 = 1 << 1;

/// Index of a data rate.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i8)]
pub enum Ar6kWmiBitRate {
    Auto = -1,
    Mbps1 = 0,
    Mbps2 = 1,
    Mbps5_5 = 2,
    Mbps11 = 3,
    Mbps6 = 4,
    Mbps9 = 5,
    Mbps12 = 6,
    Mbps18 = 7,
    Mbps24 = 8,
    Mbps36 = 9,
    Mbps48 = 10,
    Mbps54 = 11,
}

calico_abi::c_enum! {
    pub enum Ar6kWmiBIFrameType {
        Beacon = 1,
        ProbeResp = 2,
        ActionMgmt = 3,
        ProbeReq = 4,
        AssocReq = 5,
        AssocResp = 6,
    }
}

wire! {
    pub struct Ar6kWmiCtrlHdr = 2 {
        /// See [`Ar6kWmiCmdId`] and [`Ar6kWmiEventId`].
        pub id: u16,
    }

    pub struct Ar6kWmiDataHdr = 2 {
        pub rssi: i8,
        /// Message type in the lower 2 bits, and the user priority in the 3 bits above.
        pub info: u8,
    }

    pub struct Ar6kWmiConnectParams = 52 {
        /// See [`Ar6kWmiNetworkType`].
        pub network_type: u8,
        /// See [`Ar6kWmiAuthModeIeee`].
        pub auth_mode_ieee: u8,
        /// See [`Ar6kWmiAuthMode`].
        pub auth_mode: u8,
        /// See [`Ar6kWmiCipherType`].
        pub pairwise_cipher_type: u8,
        pub pairwise_key_len: u8,
        pub group_cipher_type: u8,
        pub group_key_len: u8,
        pub ssid_len: u8,
        pub ssid: [u8; 32],
        pub channel_mhz: u16,
        pub bssid: MacAddr,
        pub ctrl_flags: u32,
    }

    pub struct Ar6kWmiPstreamConfig = 63 {
        pub min_service_int_msec: u32,
        pub max_service_int_msec: u32,
        pub inactivity_int_msec: u32,
        pub suspension_int_msec: u32,
        pub srv_start_time: u32,
        pub min_data_rate_bps: u32,
        pub mean_data_rate_bps: u32,
        pub peak_data_rate_bps: u32,
        pub max_burst_size: u32,
        pub delay_bound: u32,
        pub min_phy_rate_bps: u32,
        pub sba: u32,
        pub medium_time: u32,
        pub nominal_msdu: u16,
        pub max_msdu: u16,
        pub traffic_class: u8,
        /// See [`Ar6kWmiTrafficDir`].
        pub traffic_dir: u8,
        pub rx_queue_num: u8,
        /// See [`Ar6kWmiTrafficType`].
        pub traffic_type: u8,
        /// See [`Ar6kWmiVoicePSCap`].
        pub voice_ps_cap: u8,
        pub tsid: u8,
        /// "802.1d user priority"
        pub user_prio: u8,
    }

    /// The frequencies of the channels in MHz follow.
    pub struct Ar6kWmiCmdStartScan = 18 {
        pub force_bg_scan: u32,
        /// "for legacy Cisco AP compatibility"
        pub is_legacy: u32,
        /// "Maximum duration in the home channel"
        pub home_dwell_time_ms: u32,
        /// "Time interval between scans"
        pub force_scan_interval_ms: u32,
        /// See [`Ar6kWmiScanType`].
        pub scan_type: u8,
        pub num_channels: u8,
    }

    pub struct Ar6kWmiScanParams = 20 {
        pub fg_start_period_secs: u16,
        pub fg_end_period_secs: u16,
        pub bg_period_secs: u16,
        pub maxact_chdwell_time_ms: u16,
        pub pas_chdwell_time_ms: u16,
        pub short_scan_ratio: u8,
        /// Set of `AR6K_WMI_SCAN_*` flags.
        pub scan_ctrl_flags: u8,
        pub minact_chdwell_time_ms: u16,
        pub _pad: u16,
        pub max_dfsch_act_time_ms: u32,
    }

    pub struct Ar6kWmiCmdBssFilter = 8 {
        /// See [`Ar6kWmiBssFilter`].
        pub bss_filter: u8,
        pub _pad: [u8; 3],
        pub ie_mask: u32,
    }

    pub struct Ar6kWmiProbedSsid = 35 {
        pub entry_idx: u8,
        /// See [`Ar6kWmiSsidProbeMode`].
        pub mode: u8,
        pub ssid_len: u8,
        pub ssid: [u8; 32],
    }

    /// The frequencies of the channels in MHz follow.
    pub struct Ar6kWmiChannelParams = 4 {
        pub reserved: u8,
        pub scan_param: u8,
        /// See [`Ar6kWmiPhyMode`].
        pub phy_mode: u8,
        pub num_channels: u8,
    }

    pub struct Ar6kWmiCipherKey = 45 {
        pub index: u8,
        /// See [`Ar6kWmiCipherType`].
        pub kind: u8,
        /// Set of `AR6K_WMI_CIPHER_USAGE_*` flags.
        pub usage: u8,
        pub length: u8,
        /// Replay sequence counter
        pub rsc: [u8; 8],
        pub key: [u8; 32],
        /// Set of `AR6K_WMI_KEY_OP_*` flags.
        pub op_ctrl: u8,
    }

    pub struct Ar6kWmiCmdSetFrameRate = 4 {
        pub enable_frame_mask: u8,
        /// The IEEE frame type in the lower 4 bits, and the subtype above.
        pub frame_type: u8,
        /// One bit for each [`Ar6kWmiBitRate`].
        pub frame_rate_mask: u16,
    }

    pub struct Ar6kWmiCmdSetBitRate = 3 {
        pub data_rate_idx: i8,
        pub mgmt_rate_idx: i8,
        pub ctrl_rate_idx: i8,
    }

    pub struct Ar6kWmixDbgLogCfgModule = 8 {
        pub cfgvalid: u32,
        pub dbglog_config: u32,
    }

    pub struct Ar6kWmiEvtReady = 7 {
        pub macaddr: MacAddr,
        pub phy_capability: u8,
    }

    /// The elements of the beacon, the association request and the response follow.
    pub struct Ar6kWmiEvtConnected = 19 {
        pub channel_mhz: u16,
        pub bssid: MacAddr,
        pub listen_interval: u16,
        pub beacon_interval: u16,
        /// See [`Ar6kWmiNetworkType`].
        pub network_type: u32,
        pub beacon_ie_len: u8,
        pub assoc_req_len: u8,
        pub assoc_resp_len: u8,
    }

    /// The association response follows.
    pub struct Ar6kWmiEvtDisconnected = 10 {
        pub reason_ieee: u16,
        pub bssid: MacAddr,
        pub reason: u8,
        pub assoc_resp_len: u8,
    }

    /// The frequencies of the channels in MHz follow.
    pub struct Ar6kWmiChannelList = 2 {
        pub reserved: u8,
        pub num_channels: u8,
    }

    /// The body of a beacon or probe response follows.
    pub struct Ar6kWmiBssInfoHdr = 16 {
        pub channel_mhz: u16,
        /// See [`Ar6kWmiBIFrameType`].
        pub frame_type: u8,
        pub snr: i8,
        pub rssi: i16,
        pub bssid: MacAddr,
        pub ie_mask: u32,
    }
}

impl Ar6kWmiEvtConnected {
    /// Information elements of the association request in the data after this structure.
    pub fn assoc_request_elements<'a>(&self, assoc_info: &'a [u8]) -> Option<&'a [u8]> {
        assoc_info
            .get(self.beacon_ie_len.into()..)?
            .get(..self.assoc_req_len.into())?
            .get(crate::wlan::WlanAssocReqHdr::SIZE..)
    }
}

/// What the chip reports.
pub trait Events<P> {
    /// The firmware accepts commands now.
    fn ready(&mut self, mac: MacAddr);

    /// Answer to [`Device::get_channel_list`], one bit for each channel number.
    fn channel_list(&mut self, mask: u32);

    /// The chip received a beacon or probe response with this body.
    #[doc(alias = "cb_onBssInfo")]
    fn bss_info(&mut self, info: &Ar6kWmiBssInfoHdr, body: &[u8]);

    #[doc(alias = "cb_onScanComplete")]
    fn scan_complete(&mut self, status: i32);

    /// See [`Ar6kWmiEvtConnected::assoc_request_elements`] for `assoc_info`.
    #[doc(alias = "cb_onAssoc")]
    fn connected(&mut self, info: &Ar6kWmiEvtConnected, assoc_info: &[u8]);

    #[doc(alias = "cb_onDisassoc")]
    fn disconnected(&mut self, info: &Ar6kWmiEvtDisconnected);

    /// An Ethernet frame. Its first user value is the signal strength.
    #[doc(alias = "cb_rx")]
    fn receive(&mut self, packet: P);
}

fn split<T: Wire>(data: &[u8]) -> Option<(T, &[u8])> {
    let (head, rest) = data.split_at_checked(T::SIZE)?;
    Some((T::decode(head), rest))
}

/// Handles an event. The ones that are unknown or too short have no effect.
pub(super) fn handle_event<S: System>(
    dev: &Device<S>,
    message: &[u8],
    events: &mut impl Events<S::Packet>,
) {
    let Some((header, body)) = split::<Ar6kWmiCtrlHdr>(message) else { return };
    match Ar6kWmiEventId::from_raw(header.id.into()) {
        Some(Ar6kWmiEventId::Ready) => {
            if let Some((ready, _)) = split::<Ar6kWmiEvtReady>(body)
                && dev.set_wmi_version().is_ok()
            {
                events.ready(ready.macaddr);
            }
        }
        Some(Ar6kWmiEventId::GetChannelListReply) => {
            let Some((list, channels)) = split::<Ar6kWmiChannelList>(body) else { return };
            let channels = channels.as_chunks().0.iter().take(list.num_channels.into());
            events.channel_list(channels.fold(0, |mask, freq| {
                let channel = wlan_freq_to_channel(u16::from_le_bytes(*freq).into());
                mask | 1_u32.checked_shl(channel).unwrap_or(0)
            }));
        }
        Some(Ar6kWmiEventId::BssInfo) => {
            if let Some((info, body)) = split(body) {
                events.bss_info(&info, body);
            }
        }
        Some(Ar6kWmiEventId::ScanComplete) => {
            if let Some((status, _)) = split::<u32>(body) {
                events.scan_complete(status as i32);
            }
        }
        Some(Ar6kWmiEventId::Connected) => {
            if let Some((info, assoc_info)) = split(body) {
                events.connected(&info, assoc_info);
            }
        }
        Some(Ar6kWmiEventId::Disconnected) => {
            if let Some((info, _)) = split(body) {
                events.disconnected(&info);
            }
        }
        // Only log messages come as extensions.
        Some(Ar6kWmiEventId::Extension) | None => {}
    }
}

/// Turns a data message into an Ethernet frame. Drops it if it is too short.
pub(super) fn handle_data<P: Packet>(mut packet: P, events: &mut impl Events<P>) {
    if let Some(rssi) = to_ethernet(&mut packet) {
        packet.user_mut()[0] = rssi;
        events.receive(packet);
    }
}

fn to_ethernet(packet: &mut impl Packet) -> Option<u32> {
    let header: Ar6kWmiDataHdr = packet.pop_front()?;
    let mac = NetMacHdr::read(packet.data())?;
    if mac.is_llc_snap() {
        packet.pop_header(NetMacHdr::SIZE)?;
        let llc: NetLlcSnapHdr = packet.pop_front()?;
        packet.push_front(&NetMacHdr { len_or_ethertype: llc.ethertype, ..mac })?;
    }
    Some(header.rssi.max(0) as u32)
}

/// Turns an Ethernet frame into a data message.
fn from_ethernet(packet: &mut impl Packet) -> Option<()> {
    let mac = NetMacHdr::read(packet.data())?;
    if !mac.is_llc_snap() {
        packet.pop_header(NetMacHdr::SIZE)?;
        packet.push_front(&NetLlcSnapHdr::new(mac.len_or_ethertype))?;
        let len = Be16(packet.data().len() as u16);
        packet.push_front(&NetMacHdr { len_or_ethertype: len, ..mac })?;
    }
    packet.push_front(&Ar6kWmiDataHdr::default())
}

/// Bytes that [`Device::send`] adds in front of an Ethernet frame.
pub const TX_HEADROOM: usize = Ar6kHtcFrameHdr::SIZE + Ar6kWmiDataHdr::SIZE + NetLlcSnapHdr::SIZE;

impl<S: System> Device<S> {
    /// Tells the firmware which version of this interface the driver uses.
    fn set_wmi_version(&self) -> Result<(), Error> {
        let app_host_interest =
            self.read_reg_diag(self.hia_addr + super::hia::APP_HOST_INTEREST)?;
        self.write_reg_diag(app_host_interest, AR6K_WMI_PROTOCOL_VER)
    }

    /// Prepares the firmware for other commands. The [`Receiver`](super::Receiver) has to run at
    /// the same time. The functions tell whether [`Events::ready`] and [`Events::channel_list`]
    /// happened.
    #[doc(alias = "ar6kWmiStartup")]
    pub fn startup(
        &self,
        is_ready: impl Fn() -> bool,
        has_channels: impl Fn() -> bool,
    ) -> Result<(), Error> {
        while !is_ready() {
            self.host().sleep_us(1000);
        }
        self.set_error_report_bitmask(AR6K_WMI_ERPT_ALL)?;
        self.config_debug_module(u32::MAX, 0)?;
        self.set_hb_timeout(0)?;
        self.get_channel_list()?;
        while !has_channels() {
            self.host().sleep_us(1000);
        }
        Ok(())
    }

    /// Sends an Ethernet frame. It needs [`TX_HEADROOM`].
    #[doc(alias = "ar6kWmiTx")]
    pub fn send(&self, packet: &mut S::Packet) -> Result<(), Error> {
        from_ethernet(packet).ok_or(Error::InvalidPacket)?;
        self.send_message(self.data_endpoints[2], packet)
    }

    /// Sends a command with parameters that [`Wire`] encodes.
    #[doc(alias("ar6kWmiSimpleCmdWithParam8", "ar6kWmiSimpleCmdWithParam32"))]
    pub fn command<T: Wire>(&self, id: Ar6kWmiCmdId, params: &T) -> Result<(), Error> {
        self.command_with(id, T::SIZE, |out| params.encode(out))
    }

    /// Sends a command without parameters.
    #[doc(alias = "ar6kWmiSimpleCmd")]
    pub fn simple_command(&self, id: Ar6kWmiCmdId) -> Result<(), Error> {
        self.command_with(id, 0, |_| {})
    }

    /// Sends a command with `len` bytes of parameters.
    fn command_with(
        &self,
        id: Ar6kWmiCmdId,
        len: usize,
        encode: impl FnOnce(&mut [u8]),
    ) -> Result<(), Error> {
        const HEADROOM: usize = Ar6kHtcFrameHdr::SIZE + Ar6kWmiCtrlHdr::SIZE;
        let mut packet = loop {
            match self.system.alloc(HEADROOM, len, NetBufPool::Tx) {
                Some(packet) => break packet,
                None => self.host().sleep_us(1000),
            }
        };
        encode(packet.data_mut());
        packet.push_front(&Ar6kWmiCtrlHdr { id: id as u16 }).ok_or(Error::InvalidPacket)?;
        self.send_message(self.ctrl_endpoint, &mut packet)
    }

    /// Connects to a network. [`Events::connected`] or [`Events::disconnected`] follows.
    #[doc(alias = "ar6kWmiConnect")]
    pub fn connect(&self, params: &Ar6kWmiConnectParams) -> Result<(), Error> {
        self.command(Ar6kWmiCmdId::Connect, params)
    }

    #[doc(alias = "ar6kWmiDisconnect")]
    pub fn disconnect(&self) -> Result<(), Error> {
        self.simple_command(Ar6kWmiCmdId::Disconnect)
    }

    /// Waits for the commands before this one.
    pub fn synchronize(&self) -> Result<(), Error> {
        self.command(Ar6kWmiCmdId::Synchronize, &0_u8)
    }

    #[doc(alias = "ar6kWmiCreatePstream")]
    pub fn create_pstream(&self, config: &Ar6kWmiPstreamConfig) -> Result<(), Error> {
        self.command(Ar6kWmiCmdId::CreatePstream, config)
    }

    /// Scans the channels of [`Self::set_channel_params`].
    #[doc(alias = "ar6kWmiStartScan")]
    pub fn start_scan(&self, kind: Ar6kWmiScanType, home_dwell_time_ms: u32) -> Result<(), Error> {
        let scan_type = kind as u8;
        let command = Ar6kWmiCmdStartScan { home_dwell_time_ms, scan_type, ..Default::default() };
        self.command(Ar6kWmiCmdId::StartScan, &command)
    }

    #[doc(alias = "ar6kWmiSetScanParams")]
    pub fn set_scan_params(&self, params: &Ar6kWmiScanParams) -> Result<(), Error> {
        self.command(Ar6kWmiCmdId::SetScanParams, params)
    }

    #[doc(alias = "ar6kWmiSetBssFilter")]
    pub fn set_bss_filter(&self, filter: Ar6kWmiBssFilter, ie_mask: u32) -> Result<(), Error> {
        let command =
            Ar6kWmiCmdBssFilter { bss_filter: filter as u8, ie_mask, ..Default::default() };
        self.command(Ar6kWmiCmdId::SetBssFilter, &command)
    }

    #[doc(alias = "ar6kWmiSetProbedSsid")]
    pub fn set_probed_ssid(&self, ssid: &Ar6kWmiProbedSsid) -> Result<(), Error> {
        self.command(Ar6kWmiCmdId::SetProbedSsid, ssid)
    }

    #[doc(alias = "ar6kWmiSetDiscTimeout")]
    pub fn set_disc_timeout(&self, timeout: u8) -> Result<(), Error> {
        self.command(Ar6kWmiCmdId::SetDiscTimeout, &timeout)
    }

    #[doc(alias = "ar6kWmiGetChannelList")]
    pub fn get_channel_list(&self) -> Result<(), Error> {
        self.simple_command(Ar6kWmiCmdId::GetChannelList)
    }

    /// Chooses channels from a mask of channel numbers. An empty one allows all.
    #[doc(alias = "ar6kWmiSetChannelParams")]
    pub fn set_channel_params(&self, scan_param: u8, channel_mask: u32) -> Result<(), Error> {
        const MASK_5GHZ: u32 = 0x7f_c000;
        const MASK_2GHZ: u32 = 0x00_3fff;

        let mask = channel_mask & (MASK_5GHZ | MASK_2GHZ);
        let num_channels = mask.count_ones() as u8;
        let phy_mode = if mask != 0 && mask & MASK_2GHZ == 0 {
            Ar6kWmiPhyMode::Mode11A
        } else {
            Ar6kWmiPhyMode::Mode11G
        };
        let header = Ar6kWmiChannelParams {
            scan_param,
            phy_mode: phy_mode as u8,
            num_channels,
            ..Default::default()
        };
        let len = Ar6kWmiChannelParams::SIZE + 2 * usize::from(num_channels);
        self.command_with(Ar6kWmiCmdId::SetChannelParams, len, |out| {
            header.encode(out);
            let channels = (0..32).filter(|ch| mask & 1 << ch != 0);
            let out = out[Ar6kWmiChannelParams::SIZE..].as_chunks_mut().0;
            for (out, channel) in out.iter_mut().zip(channels) {
                *out = (wlan_channel_to_freq(channel) as u16).to_le_bytes();
            }
        })
    }

    #[doc(alias = "ar6kWmiSetPowerMode")]
    pub fn set_power_mode(&self, mode: Ar6kWmiPowerMode) -> Result<(), Error> {
        self.command(Ar6kWmiCmdId::SetPowerMode, &(mode as u8))
    }

    #[doc(alias = "ar6kWmiAddCipherKey")]
    pub fn add_cipher_key(&self, key: &Ar6kWmiCipherKey) -> Result<(), Error> {
        self.command(Ar6kWmiCmdId::AddCipherKey, key)
    }

    #[doc(alias = "ar6kWmiSetErrorReportBitmask")]
    pub fn set_error_report_bitmask(&self, bitmask: u32) -> Result<(), Error> {
        self.command(Ar6kWmiCmdId::TargetErrorReportBitmask, &bitmask)
    }

    #[doc(alias = "ar6kWmiSetKeepAlive")]
    pub fn set_keep_alive(&self, interval: u8) -> Result<(), Error> {
        self.command(Ar6kWmiCmdId::SetKeepAlive, &interval)
    }

    #[doc(alias = "ar6kWmiSetWscStatus")]
    pub fn set_wsc_status(&self, enable: bool) -> Result<(), Error> {
        self.command(Ar6kWmiCmdId::SetWscStatus, &u8::from(enable))
    }

    /// Sets how often the firmware reports that it is alive. 0 is never.
    #[doc(alias = "ar6kWmiSetHbTimeout")]
    pub fn set_hb_timeout(&self, timeout: u32) -> Result<(), Error> {
        self.command(Ar6kWmiCmdId::SetHbTimeout, &timeout)
    }

    /// Limits the data rates for a kind of management or control frame. An empty mask removes the
    /// limit.
    #[doc(alias = "ar6kWmiSetFrameRate")]
    pub fn set_frame_rate(
        &self,
        ieee_frame_type: u8,
        ieee_frame_subtype: u8,
        rate_mask: u16,
    ) -> Result<(), Error> {
        let command = Ar6kWmiCmdSetFrameRate {
            enable_frame_mask: (rate_mask != 0).into(),
            frame_type: ieee_frame_type & 0xf | ieee_frame_subtype << 4,
            frame_rate_mask: rate_mask,
        };
        self.command(Ar6kWmiCmdId::SetFrameRate, &command)
    }

    #[doc(alias = "ar6kWmiSetBitRate")]
    pub fn set_bit_rate(
        &self,
        data: Ar6kWmiBitRate,
        mgmt: Ar6kWmiBitRate,
        ctrl: Ar6kWmiBitRate,
    ) -> Result<(), Error> {
        let command = Ar6kWmiCmdSetBitRate {
            data_rate_idx: data as i8,
            mgmt_rate_idx: mgmt as i8,
            ctrl_rate_idx: ctrl as i8,
        };
        self.command(Ar6kWmiCmdId::SetBitRate, &command)
    }

    /// Tells the firmware that the driver ends.
    #[doc(alias = "ar6kWmiHostExitNotify")]
    pub fn host_exit_notify(&self) -> Result<(), Error> {
        self.simple_command(Ar6kWmiCmdId::HostExitNotify)
    }

    #[doc(alias = "ar6kWmixConfigDebugModuleCmd")]
    pub fn config_debug_module(&self, cfgvalid: u32, dbglog_config: u32) -> Result<(), Error> {
        let config = Ar6kWmixDbgLogCfgModule { cfgvalid, dbglog_config };
        self.command_with(Ar6kWmiCmdId::Extension, 4 + Ar6kWmixDbgLogCfgModule::SIZE, |out| {
            (Ar6kWmixCmdId::DbgLogCfgModule as u32).encode(out);
            config.encode(&mut out[4..]);
        })
    }
}
