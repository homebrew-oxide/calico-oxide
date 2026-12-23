// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Management frames to send.

use super::{Device, System, regs::*};
use crate::{
    netbuf::{MacAddr, NetBufPool, Packet},
    wlan::*,
};

const MAX_SIZE: usize = 0x100;

const CAP_ESS: u16 = 1 << 0;
const CAP_PRIVACY: u16 = 1 << 4;
const CAP_SHORT_PREAMBLE: u16 = 1 << 5;

/// Marks a rate that every station has to support.
const BASIC_RATE: u8 = 1 << 7;

fn push_element(packet: &mut impl Packet, id: WlanEid, data: &[u8]) -> Option<()> {
    packet.push_back(&WlanIeHdr { id: id as u8, len: data.len().try_into().ok()? })?;
    packet.push_trailer(data.len())?.copy_from_slice(data);
    Some(())
}

impl<S: System> Device<S> {
    fn new_mgmt_frame(&self, target: MacAddr, kind: WlanMgmtType, flags: u16) -> Option<S::Packet> {
        let mut packet = self.system.alloc(0, MAX_SIZE, NetBufPool::Tx)?;
        packet.set_extent(0, 0);
        packet.push_back(&WlanMacHdr {
            fc: FrameCtrl::new(WlanFrameType::Management, kind as u32).with(flags),
            rx_addr: target,
            tx_addr: self.calib.header().mac_addr,
            xtra_addr: self.bssid,
            ..Default::default()
        })?;
        Some(packet)
    }

    pub(super) fn new_probe_request(&self, bssid: MacAddr, ssid: &[u8]) -> Option<S::Packet> {
        let mut packet = self.new_mgmt_frame(bssid, WlanMgmtType::ProbeReq, 0)?;
        push_element(&mut packet, WlanEid::Ssid, ssid)?;
        // 1, 2, 5.5 and 11 Mbps. The hardware cannot send the last two, which 802.11b demands.
        // Access points still work with it, and most ignore the basic rates in this frame.
        let rates = [2, 4, 11, 22].map(|rate| rate | BASIC_RATE);
        push_element(&mut packet, WlanEid::SupportedRates, &rates)?;
        Some(packet)
    }

    /// Without a challenge, this starts the authentication. Answers to a challenge are encrypted.
    pub(super) fn new_auth(&self, header: &WlanAuthHdr, challenge: &[u8]) -> Option<S::Packet> {
        let is_answer = !challenge.is_empty() && header.sequence_num == 3;
        let flags = if is_answer { FrameCtrl::WEP } else { 0 };
        let mut packet = self.new_mgmt_frame(self.bssid, WlanMgmtType::Auth, flags)?;
        packet.push_back(header)?;
        if !challenge.is_empty() {
            push_element(&mut packet, WlanEid::ChallengeText, challenge)?;
        }
        Some(packet)
    }

    pub(super) fn new_assoc_request(&self, fake_cck_rates: bool) -> Option<S::Packet> {
        let mut packet = self.new_mgmt_frame(self.bssid, WlanMgmtType::AssocReq, 0)?;
        let mut capabilities = CAP_ESS;
        if self.wep_enabled {
            capabilities |= CAP_PRIVACY;
        }
        if self.has_short_preamble() {
            capabilities |= CAP_SHORT_PREAMBLE;
        }
        let interval = self.read(W_LISTENINT);
        packet.push_back(&WlanAssocReqHdr { capabilities, interval })?;
        push_element(&mut packet, WlanEid::Ssid, &self.ssid[..self.ssid_len])?;
        let rates = [2 | BASIC_RATE, 4 | BASIC_RATE, 11, 22];
        let count = if fake_cck_rates { 4 } else { 2 };
        push_element(&mut packet, WlanEid::SupportedRates, &rates[..count])?;
        Some(packet)
    }

    pub(super) fn new_deauth(&self, reason: u16) -> Option<S::Packet> {
        let mut packet = self.new_mgmt_frame(self.bssid, WlanMgmtType::Deauth, 0)?;
        packet.push_back(&reason)?;
        Some(packet)
    }
}
