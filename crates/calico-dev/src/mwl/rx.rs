// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Received frames.

use super::{Device, MWL_MAC_RAM_SZ, MwlStatus, PacketQueue, System, irq::*, regs::*};
use crate::{
    netbuf::{NetBufPool, NetLlcSnapHdr, NetMacHdr, Packet},
    wire::{Wire, wire},
    wlan::*,
};

/// Beacons are frequent, so they do not go through the packet heap unless they are larger.
pub(super) const BEACON_BUFFER_SIZE: usize = 1024;

calico_abi::c_enum! {
    pub enum MwlRxType {
        IeeeMgmtOther = 0,
        IeeeBeacon = 1,
        IeeeCtrl = 5,
        IeeeData = 8,
        MpCmdFrame = 12,
        MpEndFrame = 13,
        MpReplyFrame = 14,
        Null = 15,
    }
}

wire! {
    /// Header that the hardware puts in front of received frames.
    pub struct MwlDataRxHdr = 12 {
        pub status: u16,
        pub next_frame_offset: u16,
        pub timestamp: u16,
        pub service_rate: u16,
        pub mpdu_len: u16,
        pub rssi: u16,
    }
}

impl MwlDataRxHdr {
    const IS_FRAGMENT: u16 = 1 << 9;
    const MATCHES_BSSID: u16 = 1 << 15;

    pub fn kind(&self) -> Option<MwlRxType> {
        MwlRxType::from_raw(u32::from(self.status) & 0xf)
    }
}

/// Converts the signal strength in [`MwlDataRxHdr`].
#[doc(alias = "mwlDecodeRssi")]
pub const fn mwl_decode_rssi(raw: u16) -> u8 {
    let rssi = (raw & 0xfc) >> 2;
    (if raw & 2 != 0 { rssi } else { rssi + 25 }) as u8
}

/// Converts a data frame to an Ethernet frame. Returns `None` if it is too short.
#[doc(alias = "mwlDevWlanToDix")]
pub fn wlan_to_dix(packet: &mut impl Packet) -> Option<()> {
    let header: WlanMacHdr = packet.pop_front()?;
    let llc: NetLlcSnapHdr = packet.pop_front()?;
    let to_ds = header.fc.has(FrameCtrl::TO_DS);
    let from_ds = header.fc.has(FrameCtrl::FROM_DS);
    packet.push_front(&NetMacHdr {
        dst_mac: if to_ds { header.xtra_addr } else { header.rx_addr },
        src_mac: if from_ds { header.xtra_addr } else { header.tx_addr },
        len_or_ethertype: llc.ethertype,
    })
}

/// Reads the next bytes of the receive buffer. The size has to be even.
fn read_rx(system: &impl System, out: &mut [u8]) {
    for bytes in out.as_chunks_mut().0 {
        *bytes = system.read(W_RXBUF_RD_DATA).to_le_bytes();
    }
}

impl<S: System> Device<S> {
    fn read_rx_packet(&self, len: usize) -> S::Packet {
        loop {
            if let Some(mut packet) = self.system.alloc(0, len, NetBufPool::Rx) {
                read_rx(&self.system, packet.data_mut());
                return packet;
            }
            self.system.sleep_us(1000);
        }
    }

    pub(super) fn receive_frames(&mut self) {
        loop {
            let cursor = self.read(W_RXBUF_READCSR);
            if cursor == self.system.with_irq_state(|s| s.rx_write_cursor) {
                break;
            }
            let start = u32::from(cursor) * 2;
            self.write(W_RXBUF_RD_ADDR, start as u16);
            let mut header = [0; MwlDataRxHdr::SIZE];
            read_rx(&self.system, &mut header);
            let header = MwlDataRxHdr::decode(&header);

            self.receive_frame(&header);

            let mut end = start + MwlDataRxHdr::SIZE as u32 + u32::from(header.mpdu_len);
            end = end.next_multiple_of(4);
            if end >= MWL_MAC_RAM_SZ {
                end -= MWL_MAC_RAM_SZ - u32::from(self.layout.rx);
            }
            self.write(W_RXBUF_READCSR, (end / 2) as u16);
        }
    }

    fn receive_frame(&mut self, rx: &MwlDataRxHdr) {
        let len = usize::from(rx.mpdu_len).next_multiple_of(2);
        if rx.status & MwlDataRxHdr::IS_FRAGMENT != 0 || len < WlanMacHdr::SIZE {
            return;
        }
        match rx.kind() {
            Some(MwlRxType::IeeeBeacon) if len <= BEACON_BUFFER_SIZE => {
                read_rx(&self.system, &mut self.rx_beacon[..len]);
                self.handle_beacon(&self.rx_beacon[..len], rx);
            }
            Some(MwlRxType::IeeeBeacon) => {
                let packet = self.read_rx_packet(len);
                self.handle_beacon(packet.data(), rx);
            }
            Some(MwlRxType::IeeeMgmtOther) => {
                let packet = self.read_rx_packet(len);
                let fc = WlanMacHdr::decode(packet.data()).fc;
                if fc.kind() != Some(WlanFrameType::Management) {
                } else if fc.subtype() == WlanMgmtType::ProbeResp as u32 {
                    self.handle_probe_response(packet.data(), rx);
                } else {
                    self.rx_mgmt.push(packet);
                    self.push_task(Task::RxMgmt);
                }
            }
            Some(MwlRxType::IeeeData) if self.status() == MwlStatus::Class3 => {
                let mut packet = self.read_rx_packet(len);
                let fc = WlanMacHdr::decode(packet.data()).fc;
                if fc.kind() == Some(WlanFrameType::Data) && fc.subtype() & WLAN_DATA_IS_NULL == 0 {
                    packet.user_mut()[0] = mwl_decode_rssi(rx.rssi).into();
                    self.rx_data.push(packet);
                    self.push_task(Task::RxData);
                }
            }
            _ => {}
        }
    }

    fn handle_beacon(&self, frame: &[u8], rx: &MwlDataRxHdr) {
        let mac = WlanMacHdr::decode(frame);
        let body = &frame[WlanMacHdr::SIZE..];
        if mac.fc.kind() != Some(WlanFrameType::Management)
            || mac.fc.subtype() != WlanMgmtType::Beacon as u32
        {
            return;
        }
        let Some((mut desc, extra)) = wlan_parse_beacon(body) else {
            return;
        };
        desc.bssid = mac.tx_addr;
        desc.rssi = mwl_decode_rssi(rx.rssi);

        if let Some(cfp) = extra.cfp
            && mac.duration & 0x8000 != 0
        {
            self.write(W_CONTENTFREE, cfp.dur_remaining);
        }
        if !self.accepts_any_bssid() && rx.status & MwlDataRxHdr::MATCHES_BSSID == 0 {
            return;
        }

        let beacon = WlanBeaconHdr::decode(body);
        match self.system.with_irq_state(|s| s.mlme) {
            MlmeState::ScanBusy => self.report_bss(&desc, &extra),
            MlmeState::JoinBusy => self.join(&beacon, &extra),
            _ => {}
        }

        let has_sync = self.system.with_irq_state(|s| {
            if s.has_beacon_sync {
                s.beacon_loss_count = 0;
            }
            s.has_beacon_sync
        });
        if has_sync && beacon.interval != 0 {
            self.expect_next_beacon(&beacon);
        }
    }

    /// Sets the time of the next beacon. The hardware already set its clock to that of the network.
    ///
    /// A beacon can be late when the medium is busy, but the next one still comes at a multiple of
    /// the interval.
    fn expect_next_beacon(&self, beacon: &WlanBeaconHdr) {
        let interval = u64::from(beacon.interval) << 10;
        let next = (u64::from_le_bytes(beacon.timestamp) / interval + 1).wrapping_mul(interval);
        self.write(W_US_COMPARE3, (next >> 48) as u16);
        self.write(W_US_COMPARE2, (next >> 32) as u16);
        self.write(W_US_COMPARE1, (next >> 16) as u16);
        self.write(W_US_COMPARE0, next as u16 | 1);
    }

    fn handle_probe_response(&self, frame: &[u8], rx: &MwlDataRxHdr) {
        if self.system.with_irq_state(|s| s.mlme) != MlmeState::ScanBusy {
            return;
        }
        if let Some((mut desc, extra)) = wlan_parse_beacon(&frame[WlanMacHdr::SIZE..]) {
            desc.bssid = WlanMacHdr::decode(frame).tx_addr;
            desc.rssi = mwl_decode_rssi(rx.rssi);
            self.report_bss(&desc, &extra);
        }
    }

    #[cold]
    #[inline(never)]
    pub(super) fn handle_mgmt_frame(&mut self) {
        let Some(mut packet) = self.rx_mgmt.pop() else {
            return;
        };
        if !self.rx_mgmt.is_empty() {
            self.push_task(Task::RxMgmt);
        }
        let Some(header) = packet.pop_front::<WlanMacHdr>() else {
            return;
        };
        let (status, mlme) = self.system.with_irq_state(|s| (s.status, s.mlme));
        match WlanMgmtType::from_raw(header.fc.subtype()) {
            Some(WlanMgmtType::AssocResp) if mlme == MlmeState::AssocBusy => {
                self.handle_assoc_response(&mut packet);
            }
            Some(WlanMgmtType::Auth) if mlme == MlmeState::AuthBusy => {
                self.handle_auth(&mut packet);
            }
            Some(WlanMgmtType::Disassoc) if status == MwlStatus::Class3 => {
                self.handle_state_loss(&mut packet, MwlStatus::Class2);
            }
            Some(WlanMgmtType::Deauth)
                if matches!(status, MwlStatus::Class2 | MwlStatus::Class3) =>
            {
                self.handle_state_loss(&mut packet, MwlStatus::Class1);
            }
            _ => {}
        }
    }

    pub(super) fn handle_data_frame(&mut self) {
        let Some(packet) = self.rx_data.pop() else {
            return;
        };
        if !self.rx_data.is_empty() {
            self.push_task(Task::RxData);
        }
        self.callbacks.receive(self, packet);
    }
}
