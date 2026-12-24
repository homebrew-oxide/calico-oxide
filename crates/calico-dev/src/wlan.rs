// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! IEEE 802.11 frames and descriptions of networks.

use crate::{
    netbuf::MacAddr,
    wire::{Wire, wire},
};

/// Organizationally-unique identifiers, as [`wlan_decode_oui`] returns them.
pub const WLAN_OUI_NINTENDO: u32 = 0x0009bf;
pub const WLAN_OUI_IEEE: u32 = 0x000fac;
pub const WLAN_OUI_MICROSOFT: u32 = 0x0050f2;

/// Maximum number of networks that a scan finds.
pub const WLAN_MAX_BSS_ENTRIES: usize = 32;
/// Maximum length in bytes of a SSID
pub const WLAN_MAX_SSID_LEN: usize = 32;
/// Maximum length in bytes of a WEP-40 key
pub const WLAN_WEP_40_LEN: usize = 5;
/// Maximum length in bytes of a WEP-104 key
pub const WLAN_WEP_104_LEN: usize = 13;
/// Maximum length in bytes of a WEP-128 key
pub const WLAN_WEP_128_LEN: usize = 16;
/// Maximum length in bytes of a WPA-PSK key
pub const WLAN_WPA_PSK_LEN: usize = 32;

/// RSSI for one bar of signal strength
pub const WLAN_RSSI_STRENGTH_1: u32 = 10;
/// RSSI for two bars of signal strength
pub const WLAN_RSSI_STRENGTH_2: u32 = 16;
/// RSSI for three bars of signal strength
pub const WLAN_RSSI_STRENGTH_3: u32 = 21;

/// Address that stands for every station.
pub const MAC_BROADCAST: MacAddr = [0xff; 6];

calico_abi::c_enum! {
    pub enum WlanFrameType {
        Management = 0,
        Control = 1,
        Data = 2,
    }
}

calico_abi::c_enum! {
    pub enum WlanMgmtType {
        AssocReq = 0,
        AssocResp = 1,
        ReassocReq = 2,
        ReassocResp = 3,
        ProbeReq = 4,
        ProbeResp = 5,
        Beacon = 8,
        Atim = 9,
        Disassoc = 10,
        Auth = 11,
        Deauth = 12,
        Action = 13,
    }
}

calico_abi::c_enum! {
    pub enum WlanCtrlType {
        BlockAckReq = 8,
        BlockAck = 9,
        PsPoll = 10,
        Rts = 11,
        Cts = 12,
        Ack = 13,
        CfEnd = 14,
        CfEndCfAck = 15,
    }
}

/// Flags in the subtype of data frames.
pub const WLAN_DATA_CF_ACK: u32 = 1 << 0;
pub const WLAN_DATA_CF_POLL: u32 = 1 << 1;
pub const WLAN_DATA_IS_NULL: u32 = 1 << 2;
pub const WLAN_DATA_IS_QOS: u32 = 1 << 3;

calico_abi::c_enum! {
    /// Information element IDs
    pub enum WlanEid {
        Ssid = 0,
        SupportedRates = 1,
        DsParamSet = 3,
        CfParamSet = 4,
        Tim = 5,
        ChallengeText = 16,
        Rsn = 48,
        SupportedRatesEx = 50,
        /// Also used for data of the console vendor
        Vendor = 221,
    }
}

/// Frame control field.
#[doc(alias = "WlanFrameCtrl")]
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct FrameCtrl(pub u16);

impl FrameCtrl {
    pub const TO_DS: u16 = 1 << 8;
    pub const FROM_DS: u16 = 1 << 9;
    pub const MORE_FRAG: u16 = 1 << 10;
    pub const RETRY: u16 = 1 << 11;
    pub const POWER_MGMT: u16 = 1 << 12;
    pub const MORE_DATA: u16 = 1 << 13;
    pub const WEP: u16 = 1 << 14;
    pub const ORDER: u16 = 1 << 15;

    /// `subtype` is a [`WlanMgmtType`], a [`WlanCtrlType`] or a set of `WLAN_DATA_*` flags.
    pub const fn new(kind: WlanFrameType, subtype: u32) -> Self {
        Self(((kind as u32) << 2 | (subtype & 0xf) << 4) as u16)
    }

    pub const fn with(self, flags: u16) -> Self {
        Self(self.0 | flags)
    }

    pub const fn has(self, flags: u16) -> bool {
        self.0 & flags == flags
    }

    pub const fn version(self) -> u32 {
        self.0 as u32 & 3
    }

    pub const fn kind(self) -> Option<WlanFrameType> {
        WlanFrameType::from_raw(self.0 as u32 >> 2 & 3)
    }

    pub const fn subtype(self) -> u32 {
        self.0 as u32 >> 4 & 0xf
    }
}

/// Sequence control field: the fragment number in the lower 4 bits, and the sequence number.
#[doc(alias = "WlanSeqCtrl")]
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct SeqCtrl(pub u16);

impl SeqCtrl {
    pub const fn frag_num(self) -> u16 {
        self.0 & 0xf
    }

    pub const fn seq_num(self) -> u16 {
        self.0 >> 4
    }
}

macro_rules! wire_u16 {
    ($($ty:ident)*) => {$(
        impl Wire for $ty {
            const SIZE: usize = 2;

            fn decode(bytes: &[u8]) -> Self {
                Self(u16::decode(bytes))
            }

            fn encode(&self, out: &mut [u8]) {
                self.0.encode(out);
            }
        }
    )*};
}
wire_u16!(FrameCtrl SeqCtrl);

wire! {
    /// Frame header. Data frames with both [`FrameCtrl::TO_DS`] and [`FrameCtrl::FROM_DS`] have a
    /// fourth address after it.
    pub struct WlanMacHdr = 24 {
        pub fc: FrameCtrl,
        pub duration: u16,
        pub rx_addr: MacAddr,
        pub tx_addr: MacAddr,
        pub xtra_addr: MacAddr,
        pub sc: SeqCtrl,
    }

    /// Start of beacons and probe responses. [`InfoElements`] follow.
    pub struct WlanBeaconHdr = 12 {
        pub timestamp: [u8; 8],
        pub interval: u16,
        pub capabilities: u16,
    }

    /// Start of authentication frames. [`InfoElements`] follow.
    pub struct WlanAuthHdr = 6 {
        pub algorithm_id: u16,
        pub sequence_num: u16,
        pub status: u16,
    }

    /// Start of association requests. [`InfoElements`] follow.
    pub struct WlanAssocReqHdr = 4 {
        pub capabilities: u16,
        pub interval: u16,
    }

    /// Start of association responses. [`InfoElements`] follow.
    pub struct WlanAssocRespHdr = 6 {
        pub capabilities: u16,
        pub status: u16,
        pub aid: u16,
    }

    /// Header of an information element.
    pub struct WlanIeHdr = 2 {
        pub id: u8,
        pub len: u8,
    }

    /// Start of the TIM information element. The bitmap follows.
    pub struct WlanIeTim = 3 {
        pub dtim_count: u8,
        pub dtim_period: u8,
        pub bitmap_ctrl: u8,
    }

    /// CFP information element
    pub struct WlanIeCfp = 6 {
        pub count: u8,
        pub period: u8,
        pub max_duration: u16,
        pub dur_remaining: u16,
    }

    /// Start of the RSN information element. The pairwise ciphers follow.
    pub struct WlanIeRsn = 8 {
        pub version: u16,
        pub group_cipher: [u8; 4],
        pub num_pairwise_ciphers: u16,
    }

    /// Start of a vendor-specific information element
    pub struct WlanIeVendor = 4 {
        /// See [`wlan_decode_oui`].
        pub oui: [u8; 3],
        pub kind: u8,
    }

    /// Start of the information element of DS games, after its [`WlanIeVendor`]. More data follows.
    pub struct WlanIeNin = 20 {
        pub active_zone: u16,
        pub vtsf: u16,
        pub magic: u16,
        pub version: u8,
        pub platform: u8,
        pub game_id: u32,
        pub stream_code: u16,
        pub data_sz: u8,
        pub attrib: u8,
        pub cmd_sz: u16,
        pub reply_sz: u16,
    }
}

calico_abi::c_enum! {
    /// Wireless network authentication types
    pub enum WlanBssAuthType {
        Open = 0,
        Wep40 = 1,
        Wep104 = 2,
        Wep128 = 3,
        WpaPskTkip = 4,
        Wpa2PskTkip = 5,
        WpaPskAes = 6,
        Wpa2PskAes = 7,
    }
}

impl WlanBssAuthType {
    /// Bit in the authentication mask of a [`WlanBssDesc`].
    pub const fn bit(self) -> u8 {
        1 << self as u32
    }

    /// Size of the key for WEP.
    pub const fn wep_key_len(self) -> Option<usize> {
        match self {
            Self::Wep40 => Some(WLAN_WEP_40_LEN),
            Self::Wep104 => Some(WLAN_WEP_104_LEN),
            Self::Wep128 => Some(WLAN_WEP_128_LEN),
            _ => None,
        }
    }
}

/// Description of a wireless network
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
#[repr(C)]
pub struct WlanBssDesc {
    pub bssid: MacAddr,
    /// Length of the SSID in bytes (or 0 if not provided)
    pub ssid_len: u16,
    pub ssid: [u8; WLAN_MAX_SSID_LEN],
    /// Bitmask of IEEE 802.11 capabilities
    pub ieee_caps: u16,
    /// Bitmask of basic supported data rates, see [`wlan_get_rate_bit`]
    pub ieee_basic_rates: u16,
    /// Bitmask of all supported data rates
    pub ieee_all_rates: u16,
    /// In the result of a scan, the bits of all supported [`WlanBssAuthType`]s. To connect to the
    /// network, set this to one [`WlanBssAuthType`] instead.
    #[doc(alias = "auth_type")]
    pub auth_mask: u8,
    pub rssi: u8,
    /// 802.11 channel number where the network operates
    pub channel: u8,
}

impl WlanBssDesc {
    /// A value to initialize memory with.
    pub const EMPTY: Self = Self {
        bssid: [0; _],
        ssid_len: 0,
        ssid: [0; _],
        ieee_caps: 0,
        ieee_basic_rates: 0,
        ieee_all_rates: 0,
        auth_mask: 0,
        rssi: 0,
        channel: 0,
    };

    /// The SSID without padding.
    pub fn ssid(&self) -> &[u8] {
        &self.ssid[..usize::from(self.ssid_len).min(WLAN_MAX_SSID_LEN)]
    }

    /// Stores the SSID if it is not too long.
    fn set_ssid(&mut self, ssid: &[u8]) {
        if let Some(out) = self.ssid.get_mut(..ssid.len()) {
            out.copy_from_slice(ssid);
            self.ssid_len = ssid.len() as u16;
        }
    }

    /// The way to connect to the network, after the program chose one.
    pub const fn auth_type(&self) -> Option<WlanBssAuthType> {
        WlanBssAuthType::from_raw(self.auth_mask as u32)
    }

    pub const fn supports(&self, auth: WlanBssAuthType) -> bool {
        self.auth_mask & auth.bit() != 0
    }

    /// The same network with the way to connect to it.
    pub const fn with_auth_type(mut self, auth: WlanBssAuthType) -> Self {
        self.auth_mask = auth as u8;
        self
    }
}

/// BSS scan filtering parameters
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(C)]
pub struct WlanBssScanFilter {
    /// Bits of the channels to scan
    pub channel_mask: u32,
    /// Only finds this network, unless it is [`MAC_BROADCAST`]
    pub target_bssid: MacAddr,
    /// If this is not 0, the scan actively asks for the network with this SSID
    pub target_ssid_len: u16,
    pub target_ssid: [u8; WLAN_MAX_SSID_LEN],
}

/// Finds every network on all channels.
impl Default for WlanBssScanFilter {
    fn default() -> Self {
        Self {
            channel_mask: u32::MAX,
            target_bssid: MAC_BROADCAST,
            target_ssid_len: 0,
            target_ssid: [0; WLAN_MAX_SSID_LEN],
        }
    }
}

impl WlanBssScanFilter {
    /// The SSID without padding, or `None` if its length is invalid.
    pub fn ssid(&self) -> Option<&[u8]> {
        self.target_ssid.get(..usize::from(self.target_ssid_len))
    }
}

/// Key for a network: a WEP key at the start, or a [`WLAN_WPA_PSK_LEN`] byte key for WPA.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
#[repr(C, align(4))]
pub struct WlanAuthData(pub [u8; WLAN_WPA_PSK_LEN]);

const _: () = {
    assert!(size_of::<WlanBssDesc>() == 50);
    assert!(core::mem::offset_of!(WlanBssDesc, auth_mask) == 46);
    assert!(core::mem::offset_of!(WlanBssDesc, channel) == 48);
    assert!(size_of::<WlanBssScanFilter>() == 44);
    assert!(core::mem::offset_of!(WlanBssScanFilter, target_ssid) == 12);
    assert!(size_of::<WlanAuthData>() == 32);
};

/// Signal strength (0 to 3 bars) for an RSSI.
#[doc(alias = "wlanCalcSignalStrength")]
pub const fn wlan_calc_signal_strength(rssi: u32) -> u32 {
    match rssi {
        WLAN_RSSI_STRENGTH_3.. => 3,
        WLAN_RSSI_STRENGTH_2.. => 2,
        WLAN_RSSI_STRENGTH_1.. => 1,
        _ => 0,
    }
}

/// Converts a frequency in MHz to a channel number.
#[doc(alias = "wlanFreqToChannel")]
pub const fn wlan_freq_to_channel(freq_mhz: u32) -> u32 {
    match freq_mhz {
        2484 => 14,
        0..2484 => freq_mhz.saturating_sub(2407) / 5,
        2485..5000 => 15 + freq_mhz.saturating_sub(2512) / 20,
        _ => (freq_mhz - 5000) / 5,
    }
}

/// Converts a channel number to a frequency in MHz.
#[doc(alias = "wlanChannelToFreq")]
pub const fn wlan_channel_to_freq(ch: u32) -> u32 {
    match ch {
        14 => 2484,
        0..14 => 2407 + 5 * ch,
        15..27 => 2512 + 20 * (ch - 15),
        _ => 5000 + 5 * ch,
    }
}

/// Decodes a big-endian OUI.
#[doc(alias = "wlanDecodeOui")]
pub const fn wlan_decode_oui(oui: [u8; 3]) -> u32 {
    u32::from_be_bytes([0, oui[0], oui[1], oui[2]])
}

/// Data rates in units of 500 kbps. The bits of rate masks have the same order.
pub const WLAN_RATES: [u8; 12] = [2, 4, 11, 12, 18, 22, 24, 36, 48, 72, 96, 108];

/// Marks unknown rates in the rate masks of a [`WlanBssDesc`].
pub const WLAN_RATE_UNSUPPORTED: u16 = 1 << 15;

/// Bit for a data rate in units of 500 kbps, or 0 if it is unknown.
#[doc(alias = "wlanGetRateBit")]
pub fn wlan_get_rate_bit(rate: u8) -> u16 {
    WLAN_RATES.binary_search(&rate).map_or(0, |i| 1 << i)
}

/// Finds the entry for a network, or adds one if there is room. Returns `None` if the entry
/// already has a stronger signal.
#[doc(alias = "wlanFindOrAddBss")]
#[cold]
pub fn wlan_find_or_add_bss<'a>(
    table: &'a mut [WlanBssDesc],
    num_entries: &mut usize,
    bssid: &MacAddr,
    rssi: u8,
) -> Option<&'a mut WlanBssDesc> {
    let index = table.iter().take(*num_entries).position(|entry| entry.bssid == *bssid);
    match index {
        Some(i) => Some(&mut table[i]).filter(|entry| rssi > entry.rssi),
        None => {
            let entry = table.get_mut(*num_entries)?;
            *num_entries += 1;
            Some(entry)
        }
    }
}

/// Iterator over the IDs and data of information elements. It ends at the first truncated one.
#[derive(Clone, Copy, Debug)]
pub struct InfoElements<'a>(pub &'a [u8]);

impl<'a> Iterator for InfoElements<'a> {
    type Item = (u8, &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        let (&[id, len], rest) = self.0.split_first_chunk()?;
        let (data, rest) = rest.split_at_checked(len.into())?;
        self.0 = rest;
        Some((id, data))
    }
}

/// Data of a vendor-specific element.
fn vendor_data(data: &[u8], oui: u32, kind: u8) -> Option<&[u8]> {
    let header = WlanIeVendor::read(data)?;
    (wlan_decode_oui(header.oui) == oui && header.kind == kind).then(|| &data[WlanIeVendor::SIZE..])
}

const WPA_KIND: u8 = 1;

/// Finds the RSN information element, or else the last one for WPA1. The result includes its
/// header.
#[doc(alias = "wlanFindRsnOrWpaIe")]
pub fn wlan_find_rsn_or_wpa_ie(elements: &[u8]) -> Option<&[u8]> {
    let mut iter = InfoElements(elements);
    let mut wpa = None;
    loop {
        let start = iter.0;
        let Some((id, data)) = iter.next() else { return wpa };
        let element = &start[..WlanIeHdr::SIZE + data.len()];
        if id == WlanEid::Rsn as u8 {
            return Some(element);
        }
        if id == WlanEid::Vendor as u8 && vendor_data(data, WLAN_OUI_MICROSOFT, WPA_KIND).is_some()
        {
            wpa = Some(element);
        }
    }
}

/// Authentication types of an RSN or WPA information element.
#[cold]
fn parse_rsn(data: &[u8], oui: u32) -> u8 {
    let Some(header) = WlanIeRsn::read(data).filter(|h| h.version == 1) else { return 0 };
    let (ciphers, _) = data[WlanIeRsn::SIZE..].as_chunks::<4>();
    let Some(ciphers) = ciphers.get(..header.num_pairwise_ciphers.into()) else { return 0 };
    let (tkip, aes) = if oui == WLAN_OUI_IEEE {
        (WlanBssAuthType::Wpa2PskTkip, WlanBssAuthType::Wpa2PskAes)
    } else {
        (WlanBssAuthType::WpaPskTkip, WlanBssAuthType::WpaPskAes)
    };
    ciphers.iter().fold(0, |mask, &[o0, o1, o2, kind]| {
        mask | match kind {
            _ if wlan_decode_oui([o0, o1, o2]) != oui => 0,
            2 => tkip.bit(),
            4 => aes.bit(),
            _ => 0,
        }
    })
}

/// Parts of a beacon that [`WlanBssDesc`] does not include.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct WlanBssExtra<'a> {
    /// The header and the bitmap.
    pub tim: Option<(WlanIeTim, &'a [u8])>,
    pub cfp: Option<WlanIeCfp>,
    /// The header and the data after it.
    pub nin: Option<(WlanIeNin, &'a [u8])>,
}

/// Parses a beacon or probe response without its frame header. The BSSID and the RSSI are not part
/// of it, and the channel may be missing (0).
#[doc(alias = "wlanParseBeacon")]
#[cold]
#[inline(never)]
pub fn wlan_parse_beacon(body: &[u8]) -> Option<(WlanBssDesc, WlanBssExtra<'_>)> {
    const CAP_PRIVACY: u16 = 1 << 4;

    let header = WlanBeaconHdr::read(body)?;
    let mut desc = WlanBssDesc { ieee_caps: header.capabilities, ..Default::default() };
    let mut extra = WlanBssExtra::default();
    let mut has_rsn = false;
    for (id, data) in InfoElements(&body[WlanBeaconHdr::SIZE..]) {
        match WlanEid::from_raw(id.into()) {
            Some(WlanEid::Ssid) => desc.set_ssid(data),
            Some(WlanEid::SupportedRates | WlanEid::SupportedRatesEx) => {
                for rate in data {
                    let bit = match wlan_get_rate_bit(rate & 0x7f) {
                        0 => WLAN_RATE_UNSUPPORTED,
                        bit => bit,
                    };
                    desc.ieee_all_rates |= bit;
                    if rate & 0x80 != 0 {
                        desc.ieee_basic_rates |= bit;
                    }
                }
            }
            Some(WlanEid::DsParamSet) => {
                if let Some(channel) = data.first() {
                    desc.channel = *channel;
                }
            }
            Some(WlanEid::CfParamSet) => extra.cfp = WlanIeCfp::read(data).or(extra.cfp),
            Some(WlanEid::Tim) if data.len() > WlanIeTim::SIZE => {
                extra.tim = Some((WlanIeTim::decode(data), &data[WlanIeTim::SIZE..]));
            }
            Some(WlanEid::Rsn) => {
                desc.auth_mask |= parse_rsn(data, WLAN_OUI_IEEE);
                has_rsn = true;
            }
            Some(WlanEid::Vendor) => {
                if let Some(wpa) = vendor_data(data, WLAN_OUI_MICROSOFT, WPA_KIND) {
                    desc.auth_mask |= parse_rsn(wpa, WLAN_OUI_MICROSOFT);
                    has_rsn = true;
                } else if let Some(data) = vendor_data(data, WLAN_OUI_NINTENDO, 0)
                    && let Some(nin) = WlanIeNin::read(data)
                    && let Some(data) = data[WlanIeNin::SIZE..].get(..nin.data_sz.into())
                {
                    extra.nin = Some((nin, data));
                }
            }
            _ => {}
        }
    }
    if !has_rsn {
        desc.auth_mask = if desc.ieee_caps & CAP_PRIVACY != 0 {
            // Beacons do not tell the size of the WEP key.
            WlanBssAuthType::Wep40.bit()
                | WlanBssAuthType::Wep104.bit()
                | WlanBssAuthType::Wep128.bit()
        } else {
            WlanBssAuthType::Open.bit()
        };
    }
    Some((desc, extra))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    fn beacon(caps: u16, elements: &[(WlanEid, &[u8])]) -> Vec<u8> {
        let mut out = std::vec![0; 12];
        WlanBeaconHdr { interval: 100, capabilities: caps, ..Default::default() }.encode(&mut out);
        for (id, data) in elements {
            out.extend([*id as u8, data.len() as u8]);
            out.extend_from_slice(data);
        }
        out
    }

    #[test]
    fn frame_control() {
        let fc = FrameCtrl::new(WlanFrameType::Management, WlanMgmtType::Beacon as u32);
        assert_eq!(fc.0, 0x80);
        let fc = FrameCtrl::new(WlanFrameType::Data, 0).with(FrameCtrl::TO_DS | FrameCtrl::WEP);
        assert_eq!(fc.0, 0x4108);
        assert_eq!((fc.kind(), fc.subtype()), (Some(WlanFrameType::Data), 0));
        assert!(fc.has(FrameCtrl::WEP) && !fc.has(FrameCtrl::FROM_DS));
        assert_eq!((SeqCtrl(0x1234).frag_num(), SeqCtrl(0x1234).seq_num()), (4, 0x123));
    }

    #[test]
    fn channels() {
        for (channel, freq) in [(1, 2412), (13, 2472), (14, 2484), (15, 2512), (36, 5180)] {
            assert_eq!(wlan_channel_to_freq(channel), freq);
            assert_eq!(wlan_freq_to_channel(freq), channel);
        }
        assert_eq!(wlan_freq_to_channel(0), 0);
    }

    #[test]
    fn signal_strength() {
        let bars = [9, 10, 15, 16, 20, 21, 255].map(wlan_calc_signal_strength);
        assert_eq!(bars, [0, 1, 1, 2, 2, 3, 3]);
    }

    #[test]
    fn rates() {
        assert_eq!(wlan_get_rate_bit(2), 1);
        assert_eq!(wlan_get_rate_bit(22), 1 << 5);
        assert_eq!(wlan_get_rate_bit(108), 1 << 11);
        assert_eq!(wlan_get_rate_bit(3), 0);
    }

    #[test]
    fn open_network() {
        let body = beacon(
            0x21,
            &[
                (WlanEid::Ssid, b"home"),
                (WlanEid::SupportedRates, &[0x82, 0x84, 11, 22, 99]),
                (WlanEid::DsParamSet, &[6]),
                (WlanEid::Tim, &[1, 3, 0, 0x40]),
                (WlanEid::CfParamSet, &[1, 2, 3, 0, 4, 0]),
            ],
        );
        let (desc, extra) = wlan_parse_beacon(&body).unwrap();
        assert_eq!(desc.ssid(), b"home");
        assert_eq!((desc.ieee_caps, desc.channel), (0x21, 6));
        assert_eq!((desc.ieee_basic_rates, desc.ieee_all_rates), (3, 0x8027));
        assert_eq!(desc.auth_mask, WlanBssAuthType::Open.bit());
        let (tim, bitmap) = extra.tim.unwrap();
        assert_eq!((tim.dtim_period, bitmap), (3, &[0x40][..]));
        assert_eq!(extra.cfp.unwrap().dur_remaining, 4);
        assert_eq!(wlan_parse_beacon(&body[..11]), None);
        // A truncated element ends the list.
        let (desc, _) = wlan_parse_beacon(&body[..17]).unwrap();
        assert_eq!(desc.ssid_len, 0);
    }

    #[test]
    fn protected_networks() {
        let rsn = [1, 0, 0, 0x0f, 0xac, 4, 2, 0, 0, 0x0f, 0xac, 4, 0, 0x0f, 0xac, 2];
        let wpa = [0, 0x50, 0xf2, 1, 1, 0, 0, 0x50, 0xf2, 2, 1, 0, 0, 0x50, 0xf2, 2];
        let body = beacon(0x10, &[(WlanEid::Vendor, &wpa), (WlanEid::Rsn, &rsn)]);
        let (desc, _) = wlan_parse_beacon(&body).unwrap();
        assert_eq!(desc.auth_mask, 1 << 4 | 1 << 5 | 1 << 7);
        assert!(desc.supports(WlanBssAuthType::Wpa2PskAes));
        let chosen = desc.with_auth_type(WlanBssAuthType::Wpa2PskAes);
        assert_eq!(chosen.auth_type(), Some(WlanBssAuthType::Wpa2PskAes));

        let elements = &body[12..];
        assert_eq!(wlan_find_rsn_or_wpa_ie(elements), Some(&elements[18..]));
        assert_eq!(wlan_find_rsn_or_wpa_ie(&elements[..18]), Some(&elements[..18]));
        assert_eq!(wlan_find_rsn_or_wpa_ie(&elements[..17]), None);

        // More ciphers than there is data for.
        let (desc, _) = wlan_parse_beacon(&beacon(0x10, &[(WlanEid::Rsn, &rsn[..12])])).unwrap();
        assert_eq!(desc.auth_mask, 0);
        let (desc, _) = wlan_parse_beacon(&beacon(0x10, &[])).unwrap();
        assert_eq!(desc.auth_mask, 0b1110);
    }

    #[test]
    fn game_beacon() {
        let mut data = std::vec![0, 9, 0xbf, 0];
        data.resize(4 + 20, 0);
        data[4 + 8..][..4].copy_from_slice(&0x1234_5678_u32.to_le_bytes());
        data[4 + 14] = 3;
        data.extend(b"abcd");
        let body = beacon(0, &[(WlanEid::Vendor, &data)]);
        let (nin, extra) = wlan_parse_beacon(&body).unwrap().1.nin.unwrap();
        assert_eq!((nin.game_id, extra), (0x1234_5678, &b"abc"[..]));
        let body = beacon(0, &[(WlanEid::Vendor, &data[..26])]);
        assert_eq!(wlan_parse_beacon(&body).unwrap().1.nin, None);
    }

    #[test]
    fn network_table() {
        let mut table = [WlanBssDesc::default(); 2];
        let mut count = 0;
        let mut add = |id: u8, rssi| {
            let entry = wlan_find_or_add_bss(&mut table, &mut count, &[id; 6], rssi);
            entry.map(|e| (e.bssid, e.rssi) = ([id; 6], rssi)).is_some()
        };
        assert!(add(1, 10));
        assert!(!add(1, 10));
        assert!(add(1, 11));
        assert!(add(2, 5));
        assert!(!add(3, 50));
        assert_eq!((count, table[0].rssi), (2, 11));
    }
}
