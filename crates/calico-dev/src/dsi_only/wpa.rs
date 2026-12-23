// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Key negotiation of WPA2 networks with a pre-shared key.
//!
//! Networks that use TKIP are not supported, because that needs HMAC-MD5 and RC4.

use crate::{
    aes::unwrap_key,
    netbuf::{MacAddr, NetMacHdr, Packet},
    sha1::{DIGEST_LEN, hmac_sha1},
    wire::{Be16, Wire, wire},
    wlan::{InfoElements, WLAN_OUI_IEEE, WLAN_WPA_PSK_LEN, WlanEid, wlan_decode_oui},
};

pub const WPA_EAPOL_NONCE_LEN: usize = 32;
pub const WPA_EAPOL_MIC_LEN: usize = 16;
pub const WPA_EAPOL_REPLAY_LEN: usize = 8;
pub const WPA_RSC_LEN: usize = 8;
pub const WPA_RC4_IV_LEN: usize = 16;
pub const WPA_AES_BLOCK_LEN: usize = 16;
pub const WPA_AES_MAX_ROUNDS: usize = 14;

calico_abi::c_enum! {
    pub enum WpaEapolDescrType {
        Rsn = 0x02,
        Wpa = 0xfe,
    }
}

#[doc(alias = "WPA_EAPOL_DESCR_VER")]
pub const fn wpa_eapol_descr_ver(key_info: u16) -> u16 {
    key_info & 7
}

pub const WPA_EAPOL_KEY_TYPE_MASK: u16 = 1 << 3;
pub const WPA_EAPOL_KEY_TYPE_GROUP: u16 = 0 << 3;
pub const WPA_EAPOL_KEY_TYPE_PAIRWISE: u16 = 1 << 3;
pub const WPA_EAPOL_OLD_KEY_IDX_MASK: u16 = 3 << 4;

#[doc(alias = "WPA_EAPOL_OLD_KEY_IDX")]
pub const fn wpa_eapol_old_key_idx(key_info: u16) -> u16 {
    key_info >> 4 & 3
}

pub const WPA_EAPOL_KEY_INSTALL: u16 = 1 << 6;
pub const WPA_EAPOL_KEY_ACK: u16 = 1 << 7;
pub const WPA_EAPOL_KEY_MIC: u16 = 1 << 8;
pub const WPA_EAPOL_SECURE: u16 = 1 << 9;
pub const WPA_EAPOL_ERROR: u16 = 1 << 10;
pub const WPA_EAPOL_REQUEST: u16 = 1 << 11;
pub const WPA_EAPOL_ENCRYPTED: u16 = 1 << 12;

/// HMAC-SHA1 for the MIC, and AES to encrypt keys.
const DESCR_VER_AES: u16 = 2;

wire! {
    pub struct WpaEapolHdr = 4 {
        pub protocol_version: u8,
        pub packet_type: u8,
        pub packet_body_len: Be16,
    }

    pub struct WpaEapolKeyHdr = 95 {
        /// See [`WpaEapolDescrType`].
        pub descr_type: u8,
        pub key_info: Be16,
        pub key_len: Be16,
        pub key_replay_cnt: [u8; WPA_EAPOL_REPLAY_LEN],
        pub key_nonce: Nonce,
        pub key_iv: [u8; WPA_RC4_IV_LEN],
        pub key_rsc: [u8; WPA_RSC_LEN],
        pub reserved: [u8; 8],
        pub mic: [u8; WPA_EAPOL_MIC_LEN],
        pub key_data_len: Be16,
    }

    /// Key for data packets. AES only uses the first part.
    pub struct WpaKey = 32 {
        pub main: [u8; 16],
        pub tx: [u8; 8],
        pub rx: [u8; 8],
    }

    /// Pairwise keys
    pub struct WpaPtk = 64 {
        /// Key confirmation key, which protects the negotiation
        pub kck: [u8; 16],
        /// Key encryption key, which hides other keys
        pub kek: [u8; 16],
        /// Temporal key for data packets
        pub tk: WpaKey,
    }
}

pub type Nonce = [u8; WPA_EAPOL_NONCE_LEN];

/// Offset of the key header in a frame, and of the data after it.
const KEY_HDR: usize = NetMacHdr::SIZE + WpaEapolHdr::SIZE;
const KEY_DATA: usize = KEY_HDR + WpaEapolKeyHdr::SIZE;
const MIC: usize = KEY_DATA - 2 - WPA_EAPOL_MIC_LEN;

/// Expands `key` to any amount of key material.
#[doc(alias = "wpaPseudoRandomFunction")]
pub fn pseudo_random_function(out: &mut [u8], key: &[u8], label: &[u8], data: &[&[u8]]) {
    let mut parts = [&[][..]; 8];
    let count = data.len();
    parts[0] = label;
    parts[1] = &[0];
    parts[2..2 + count].copy_from_slice(data);
    for (i, out) in (0_u8..).zip(out.chunks_mut(DIGEST_LEN)) {
        let counter = [i];
        let mut parts = parts;
        parts[2 + count] = &counter;
        out.copy_from_slice(&hmac_sha1(key, &parts)[..out.len()]);
    }
}

/// Keys for the connection between two stations.
fn derive_ptk(pmk: &[u8], macs: [&MacAddr; 2], nonces: [&Nonce; 2]) -> WpaPtk {
    let mut out = [0; WpaPtk::SIZE];
    let data: [&[u8]; 4] = [
        macs[0].min(macs[1]),
        macs[0].max(macs[1]),
        nonces[0].min(nonces[1]),
        nonces[0].max(nonces[1]),
    ];
    pseudo_random_function(&mut out, pmk, b"Pairwise key expansion", &data);
    WpaPtk::decode(&out)
}

/// Authenticates everything after the MAC header. The MIC field has to be 0.
fn calc_mic(kck: &[u8], eapol: &[u8]) -> [u8; WPA_EAPOL_MIC_LEN] {
    <[u8; WPA_EAPOL_MIC_LEN]>::decode(&hmac_sha1(kck, &[eapol]))
}

/// Key that the wireless hardware has to use from now on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NewKey {
    /// Whether the key is for packets to several stations.
    pub is_group: bool,
    pub slot: u8,
    pub key: WpaKey,
    /// How many bytes of the key count: 16 for AES, 32 for TKIP.
    pub len: u8,
    /// Sequence number of the last packet with this key.
    pub rsc: [u8; WPA_RSC_LEN],
}

/// Connection to the access point.
pub trait Link {
    type Packet: Packet;

    /// Returns a packet of `len` bytes that has room for the MAC header and the headers of the
    /// hardware in front.
    fn alloc(&mut self, len: usize) -> Option<Self::Packet>;

    /// Sends an Ethernet frame.
    fn send(&mut self, packet: Self::Packet);

    fn install_key(&mut self, key: &NewKey);

    /// Returns unpredictable bytes.
    #[doc(alias = "wpaGenerateEapolNonce")]
    fn nonce(&mut self) -> Nonce;
}

/// Why the supplicant ignored a frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WpaError {
    Truncated,
    /// The frame does not belong to the negotiation of a key.
    Unexpected,
    /// The network uses TKIP.
    Unsupported,
    InvalidMic,
    /// An old frame came again.
    Replay,
    InvalidNonce,
    InvalidKeyData,
    /// There was no buffer for the reply.
    OutOfMemory,
}

/// Station that negotiates its keys with an access point.
#[doc(alias = "WpaState")]
#[derive(Clone, Debug)]
pub struct Supplicant {
    /// Information element of the association request, with its header.
    ie: [u8; 2 + 255],
    ie_len: usize,
    pmk: [u8; WLAN_WPA_PSK_LEN],
    ptk: WpaPtk,
    replay: u64,
    anonce: Nonce,
}

impl Default for Supplicant {
    fn default() -> Self {
        Self::new()
    }
}

/// Finds the group key in decrypted key data. Returns its slot and value.
fn find_gtk(data: &[u8]) -> Result<(u8, &[u8]), WpaError> {
    InfoElements(data)
        .filter(|(id, data)| *id == WlanEid::Vendor as u8 && data.len() >= 0x16)
        .find_map(|(_, data)| {
            let (&[o0, o1, o2, kind, slot, _], key) = data.split_first_chunk()?;
            (wlan_decode_oui([o0, o1, o2]) == WLAN_OUI_IEEE && kind == 1).then_some((slot, key))
        })
        .ok_or(WpaError::InvalidKeyData)
}

fn group_key((slot, gtk): (u8, &[u8]), rsc: [u8; WPA_RSC_LEN]) -> Result<NewKey, WpaError> {
    let mut key = [0; WpaKey::SIZE];
    key.get_mut(..gtk.len()).ok_or(WpaError::InvalidKeyData)?.copy_from_slice(gtk);
    Ok(NewKey { is_group: true, slot, key: WpaKey::decode(&key), len: gtk.len() as u8, rsc })
}

impl Supplicant {
    #[doc(alias = "wpaPrepare")]
    pub const fn new() -> Self {
        Self {
            ie: [0; 257],
            ie_len: 0,
            pmk: [0; WLAN_WPA_PSK_LEN],
            ptk: WpaPtk {
                kck: [0; 16],
                kek: [0; 16],
                tk: WpaKey { main: [0; 16], tx: [0; 8], rx: [0; 8] },
            },
            replay: u64::MAX,
            anonce: [0; WPA_EAPOL_NONCE_LEN],
        }
    }

    /// Prepares for a new connection.
    #[doc(alias = "wpaReset")]
    pub fn reset(&mut self, pmk: &[u8; WLAN_WPA_PSK_LEN]) {
        self.pmk = *pmk;
        self.replay = u64::MAX;
    }

    /// Sets the RSN or WPA information element of the association request, including its header.
    /// The access point compares it with the one in the negotiation.
    ///
    /// # Panics
    ///
    /// Panics if it is longer than an element can be.
    pub fn set_information_element(&mut self, ie: &[u8]) {
        self.ie[..ie.len()].copy_from_slice(ie);
        self.ie_len = ie.len();
    }

    /// Handles an Ethernet frame of type [`NetEtherType::Eapol`](crate::netbuf::NetEtherType).
    #[doc(alias = "wpaEapolRx")]
    pub fn receive<L: Link>(&mut self, link: &mut L, frame: &mut [u8]) -> Result<(), WpaError> {
        let mac = NetMacHdr::read(frame).ok_or(WpaError::Truncated)?;
        let eapol = WpaEapolHdr::read(&frame[NetMacHdr::SIZE..]).ok_or(WpaError::Truncated)?;
        if frame.len() - KEY_HDR < eapol.packet_body_len.0.into() {
            return Err(WpaError::Truncated);
        }
        let hdr = WpaEapolKeyHdr::read(&frame[KEY_HDR..]).ok_or(WpaError::Truncated)?;
        let is_rsn = match WpaEapolDescrType::from_raw(hdr.descr_type.into()) {
            Some(kind) => kind == WpaEapolDescrType::Rsn,
            None => return Err(WpaError::Unexpected),
        };
        let key_info = hdr.key_info.0;
        match wpa_eapol_descr_ver(key_info) {
            DESCR_VER_AES => {}
            1 => return Err(WpaError::Unsupported),
            _ => return Err(WpaError::Unexpected),
        }
        if key_info & WPA_EAPOL_KEY_ACK == 0 {
            return Err(WpaError::Unexpected);
        }
        let frame = frame
            .get_mut(..KEY_DATA + usize::from(hdr.key_data_len.0))
            .ok_or(WpaError::Truncated)?;

        if key_info & WPA_EAPOL_KEY_MIC != 0 {
            frame[MIC..MIC + WPA_EAPOL_MIC_LEN].fill(0);
            if calc_mic(&self.ptk.kck, &frame[NetMacHdr::SIZE..]) != hdr.mic {
                return Err(WpaError::InvalidMic);
            }
        }
        let replay = u64::from_be_bytes(hdr.key_replay_cnt);
        if replay.wrapping_sub(self.replay) as i64 <= 0 {
            return Err(WpaError::Replay);
        }
        self.replay = replay;

        let is_encrypted = if is_rsn {
            key_info & WPA_EAPOL_ENCRYPTED != 0
        } else {
            key_info & WPA_EAPOL_KEY_TYPE_MASK == WPA_EAPOL_KEY_TYPE_GROUP
        };
        let mut key_data = &mut frame[KEY_DATA..];
        if is_encrypted && !key_data.is_empty() {
            key_data = unwrap_key(&self.ptk.kek, key_data).ok_or(WpaError::InvalidKeyData)?;
        }

        let request = Request { mac, eapol, hdr, is_rsn };
        const PAIRWISE: u16 = WPA_EAPOL_KEY_TYPE_PAIRWISE;
        const PAIRWISE_MIC: u16 = WPA_EAPOL_KEY_TYPE_PAIRWISE | WPA_EAPOL_KEY_MIC;
        const GROUP_MIC: u16 = WPA_EAPOL_KEY_TYPE_GROUP | WPA_EAPOL_KEY_MIC;
        match key_info & (WPA_EAPOL_KEY_TYPE_MASK | WPA_EAPOL_KEY_MIC) {
            PAIRWISE => self.start_pairwise(link, &request),
            PAIRWISE_MIC => self.finish_pairwise(link, &request, key_data),
            GROUP_MIC => self.renew_group(link, &request, key_data),
            _ => Err(WpaError::Unexpected),
        }
    }

    /// Message 1 of 4: the access point sends its nonce, and gets the one of this station.
    fn start_pairwise<L: Link>(&mut self, link: &mut L, request: &Request) -> Result<(), WpaError> {
        self.anonce = request.hdr.key_nonce;
        let snonce = link.nonce();
        self.ptk = derive_ptk(
            &self.pmk,
            [&request.mac.dst_mac, &request.mac.src_mac],
            [&snonce, &self.anonce],
        );
        self.reply(link, request, snonce, &self.ie[..self.ie_len])
    }

    /// Message 3 of 4: both sides have the same keys now.
    fn finish_pairwise<L: Link>(
        &mut self,
        link: &mut L,
        request: &Request,
        key_data: &[u8],
    ) -> Result<(), WpaError> {
        if self.anonce != request.hdr.key_nonce {
            return Err(WpaError::InvalidNonce);
        }
        // With WPA1, the group key comes in a message of its own.
        let group = if request.is_rsn {
            Some(group_key(find_gtk(key_data)?, request.hdr.key_rsc)?)
        } else {
            None
        };
        self.reply(link, request, [0; WPA_EAPOL_NONCE_LEN], &[])?;
        link.install_key(&NewKey {
            is_group: false,
            slot: 0,
            key: self.ptk.tk,
            len: WPA_AES_BLOCK_LEN as u8,
            rsc: [0; WPA_RSC_LEN],
        });
        if let Some(group) = group {
            link.install_key(&group);
        }
        Ok(())
    }

    fn renew_group<L: Link>(
        &mut self,
        link: &mut L,
        request: &Request,
        key_data: &[u8],
    ) -> Result<(), WpaError> {
        let gtk = if request.is_rsn {
            find_gtk(key_data)?
        } else {
            (wpa_eapol_old_key_idx(request.hdr.key_info.0) as u8, key_data)
        };
        let group = group_key(gtk, request.hdr.key_rsc)?;
        self.reply(link, request, [0; WPA_EAPOL_NONCE_LEN], &[])?;
        link.install_key(&group);
        Ok(())
    }

    fn reply<L: Link>(
        &self,
        link: &mut L,
        request: &Request,
        key_nonce: Nonce,
        key_data: &[u8],
    ) -> Result<(), WpaError> {
        const KEPT_INFO: u16 = WPA_EAPOL_KEY_TYPE_MASK
            | WPA_EAPOL_OLD_KEY_IDX_MASK
            | WPA_EAPOL_SECURE
            | WPA_EAPOL_ERROR
            | WPA_EAPOL_REQUEST;

        let body_len = WpaEapolKeyHdr::SIZE + key_data.len();
        let mut packet = link.alloc(WpaEapolHdr::SIZE + body_len).ok_or(WpaError::OutOfMemory)?;
        let out = packet.data_mut();
        WpaEapolHdr { packet_body_len: Be16(body_len as u16), ..request.eapol }.encode(out);
        let (hdr, data) = out[WpaEapolHdr::SIZE..].split_at_mut(WpaEapolKeyHdr::SIZE);
        WpaEapolKeyHdr {
            descr_type: request.hdr.descr_type,
            key_info: Be16(DESCR_VER_AES | WPA_EAPOL_KEY_MIC | request.hdr.key_info.0 & KEPT_INFO),
            key_replay_cnt: request.hdr.key_replay_cnt,
            key_nonce,
            key_data_len: Be16(key_data.len() as u16),
            ..Default::default()
        }
        .encode(hdr);
        data.copy_from_slice(key_data);
        let mic = calc_mic(&self.ptk.kck, out);
        out[MIC - NetMacHdr::SIZE..][..WPA_EAPOL_MIC_LEN].copy_from_slice(&mic);
        let mac = NetMacHdr {
            dst_mac: request.mac.src_mac,
            src_mac: request.mac.dst_mac,
            len_or_ethertype: request.mac.len_or_ethertype,
        };
        packet.push_front(&mac).ok_or(WpaError::OutOfMemory)?;
        link.send(packet);
        Ok(())
    }
}

/// Headers of a frame from the access point.
struct Request {
    mac: NetMacHdr,
    eapol: WpaEapolHdr,
    hdr: WpaEapolKeyHdr,
    is_rsn: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        aes::tests::wrap_key,
        netbuf::{NetEtherType, fake::VecPacket},
    };
    use std::{vec, vec::Vec};

    /// From the reference implementation in IEEE 802.11i, annex H.3.
    #[test]
    fn prf_vector() {
        let mut out = [0; 64];
        pseudo_random_function(&mut out, &[0x0b; 20], b"prefix", &[b"Hi There"]);
        assert_eq!(out[..8], [0xbc, 0xd4, 0xc6, 0x50, 0xb3, 0x0b, 0x96, 0x84]);
        assert_eq!(out[56..], [0xdb, 0x83, 0x73, 0x69, 0x83, 0x56, 0xcf, 0x5a]);
    }

    const AP: MacAddr = [2; 6];
    const STATION: MacAddr = [9; 6];
    const PMK: [u8; 32] = [0x42; 32];
    const SNONCE: Nonce = [0x55; 32];
    const ANONCE: Nonce = [0x77; 32];

    #[derive(Default)]
    struct FakeLink {
        sent: Vec<VecPacket>,
        keys: Vec<NewKey>,
    }

    impl Link for FakeLink {
        type Packet = VecPacket;

        fn alloc(&mut self, len: usize) -> Option<VecPacket> {
            Some(VecPacket::new(30, &vec![0xcc; len]))
        }

        fn send(&mut self, packet: VecPacket) {
            self.sent.push(packet);
        }

        fn install_key(&mut self, key: &NewKey) {
            self.keys.push(*key);
        }

        fn nonce(&mut self) -> Nonce {
            SNONCE
        }
    }

    fn ptk() -> WpaPtk {
        derive_ptk(&PMK, [&AP, &STATION], [&ANONCE, &SNONCE])
    }

    fn message(info: u16, replay: u64, data: &[u8]) -> Vec<u8> {
        let mut out = vec![0; KEY_DATA];
        NetMacHdr {
            dst_mac: STATION,
            src_mac: AP,
            len_or_ethertype: Be16(NetEtherType::Eapol as u16),
        }
        .encode(&mut out);
        let len = Be16((WpaEapolKeyHdr::SIZE + data.len()) as u16);
        WpaEapolHdr { protocol_version: 2, packet_type: 3, packet_body_len: len }
            .encode(&mut out[NetMacHdr::SIZE..]);
        WpaEapolKeyHdr {
            descr_type: 2,
            key_info: Be16(info | WPA_EAPOL_KEY_ACK | DESCR_VER_AES),
            key_replay_cnt: replay.to_be_bytes(),
            key_nonce: ANONCE,
            key_rsc: [6; 8],
            key_data_len: Be16(data.len() as u16),
            ..Default::default()
        }
        .encode(&mut out[KEY_HDR..]);
        out.extend_from_slice(data);
        if info & WPA_EAPOL_KEY_MIC != 0 {
            let mic = calc_mic(&ptk().kck, &out[NetMacHdr::SIZE..]);
            out[MIC..][..16].copy_from_slice(&mic);
        }
        out
    }

    /// Key data with the RSN element of the access point, the group key and padding.
    fn wrapped_gtk() -> Vec<u8> {
        let mut data = vec![48, 2, 1, 0, 0xdd, 0x16, 0, 0x0f, 0xac, 1, 2, 0];
        data.extend([0x33; 16]);
        data.extend([0xdd, 0, 0, 0]);
        wrap_key(&ptk().kek, &data)
    }

    const MESSAGE_3: u16 = WPA_EAPOL_KEY_TYPE_PAIRWISE
        | WPA_EAPOL_KEY_MIC
        | WPA_EAPOL_KEY_INSTALL
        | WPA_EAPOL_SECURE
        | WPA_EAPOL_ENCRYPTED;

    fn check_reply(packet: &VecPacket, info: u16, data: &[u8]) -> WpaEapolKeyHdr {
        let mut frame = packet.data().to_vec();
        let mac = NetMacHdr::decode(&frame);
        assert_eq!((mac.dst_mac, mac.src_mac, mac.len_or_ethertype.0), (AP, STATION, 0x888e));
        let hdr = WpaEapolKeyHdr::decode(&frame[KEY_HDR..]);
        assert_eq!(hdr.key_info.0, info | WPA_EAPOL_KEY_MIC | DESCR_VER_AES);
        assert_eq!(&frame[KEY_DATA..], data);
        frame[MIC..][..16].fill(0);
        assert_eq!(hdr.mic, calc_mic(&ptk().kck, &frame[NetMacHdr::SIZE..]));
        hdr
    }

    #[test]
    fn negotiation() {
        let mut link = FakeLink::default();
        let mut station = Supplicant::new();
        station.reset(&PMK);
        station.set_information_element(&[48, 2, 1, 0]);

        let mut first = message(WPA_EAPOL_KEY_TYPE_PAIRWISE, 0, &[]);
        station.receive(&mut link, &mut first).unwrap();
        let reply = check_reply(&link.sent[0], WPA_EAPOL_KEY_TYPE_PAIRWISE, &[48, 2, 1, 0]);
        assert_eq!(reply.key_nonce, SNONCE);
        assert_eq!(station.receive(&mut link, &mut first), Err(WpaError::Replay));

        let mut third = message(MESSAGE_3, 1, &wrapped_gtk());
        let mut damaged = third.clone();
        damaged[KEY_DATA] ^= 1;
        assert_eq!(station.receive(&mut link, &mut damaged), Err(WpaError::InvalidMic));
        station.receive(&mut link, &mut third).unwrap();
        let info = WPA_EAPOL_KEY_TYPE_PAIRWISE | WPA_EAPOL_SECURE;
        check_reply(&link.sent[1], info, &[]);
        assert_eq!(link.keys.len(), 2);
        assert_eq!((link.keys[0].is_group, link.keys[0].len), (false, 16));
        assert_eq!(link.keys[0].key, ptk().tk);
        let group = link.keys[1];
        assert_eq!((group.is_group, group.slot, group.len, group.rsc), (true, 2, 16, [6; 8]));
        assert_eq!(group.key.main, [0x33; 16]);

        let info = WPA_EAPOL_KEY_MIC | WPA_EAPOL_SECURE | WPA_EAPOL_ENCRYPTED;
        station.receive(&mut link, &mut message(info, 2, &wrapped_gtk())).unwrap();
        check_reply(&link.sent[2], WPA_EAPOL_SECURE, &[]);
        assert_eq!(link.keys[2], group);
    }

    #[test]
    fn rejects_bad_frames() {
        let mut link = FakeLink::default();
        let mut station = Supplicant::new();
        station.reset(&PMK);
        let mut receive = |frame: &mut [u8]| station.receive(&mut link, frame);
        let good = message(WPA_EAPOL_KEY_TYPE_PAIRWISE, 5, &[1, 2, 3]);
        for len in [0, 13, 17, KEY_HDR + 94, good.len() - 1] {
            assert_eq!(receive(&mut good.clone()[..len]), Err(WpaError::Truncated), "{len}");
        }
        let mut frame = good.clone();
        frame[KEY_HDR] = 3;
        assert_eq!(receive(&mut frame), Err(WpaError::Unexpected));
        let mut frame = good.clone();
        frame[KEY_HDR + 2] = (WPA_EAPOL_KEY_ACK | WPA_EAPOL_KEY_TYPE_PAIRWISE | 1) as u8;
        assert_eq!(receive(&mut frame), Err(WpaError::Unsupported));
        receive(&mut good.clone()).unwrap();
        let mut frame = message(MESSAGE_3 & !WPA_EAPOL_ENCRYPTED, 6, &[]);
        assert_eq!(receive(&mut frame), Err(WpaError::InvalidKeyData));
        assert_eq!(link.keys, []);
    }
}
