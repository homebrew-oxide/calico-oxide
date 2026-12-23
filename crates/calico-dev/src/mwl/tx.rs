// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Frames to send.

use super::{Device, PacketQueue, System, regs::*};
use crate::{
    netbuf::{NetLlcSnapHdr, NetMacHdr, Packet},
    wire::{Wire, wire},
    wlan::*,
};

/// Number of queues. The first one is for data and the second one for management frames.
pub const NUM_TX_QUEUES: usize = 3;
pub(super) const MGMT_QUEUE: usize = 1;

calico_abi::c_enum! {
    pub enum MwlTxEvent {
        /// The frame was too large, or the device stopped.
        Dropped = 0,
        /// The hardware has the frame.
        Queued = 1,
        Done = 2,
        /// Nobody acknowledged the frame.
        Error = 3,
    }
}

wire! {
    /// Header in front of frames for the hardware.
    pub struct MwlDataTxHdr = 12 {
        pub status: u16,
        pub mp_aid_mask: u16,
        pub retry_count: u16,
        pub app_rate: u16,
        pub service_rate: u16,
        pub mpdu_len: u16,
    }
}

/// Who wants to know what happens to a frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sender {
    Program { token: u32 },
    Deauth,
}

pub(super) struct TxQueue<Q> {
    waiting: Q,
    /// Set while the hardware has a frame.
    in_flight: Option<Sender>,
}

impl<Q> TxQueue<Q> {
    pub const fn new(waiting: Q) -> Self {
        Self { waiting, in_flight: None }
    }
}

const FCS_SIZE: usize = 4;
/// Initialization vector with the key ID before the body, and check value after it.
const WEP_IV_SIZE: usize = 4;
const WEP_ICV_SIZE: usize = 4;

/// The hardware has a frame to send at the address in the low bits.
const LOC_BUSY: u16 = 1 << 15;

impl<S: System> Device<S> {
    /// Converts an Ethernet frame to a data frame for the current network. The packet needs a
    /// headroom of 18 bytes, otherwise this returns `None`.
    #[doc(alias = "mwlDevDixToWlan")]
    pub fn dix_to_wlan(&self, packet: &mut S::Packet) -> Option<()> {
        let dix: NetMacHdr = packet.pop_front()?;
        packet.push_front(&NetLlcSnapHdr::new(dix.len_or_ethertype))?;
        let flags = FrameCtrl::TO_DS | if self.wep_enabled { FrameCtrl::WEP } else { 0 };
        packet.push_front(&WlanMacHdr {
            fc: FrameCtrl::new(WlanFrameType::Data, 0).with(flags),
            rx_addr: self.bssid,
            tx_addr: dix.src_mac,
            xtra_addr: dix.dst_mac,
            ..Default::default()
        })
    }

    /// Sends a frame with its 802.11 header. [`Callbacks::tx`](super::Callbacks::tx) gets the
    /// token.
    ///
    /// # Panics
    ///
    /// Panics if `queue` is not below [`NUM_TX_QUEUES`].
    #[doc(alias = "mwlDevTx")]
    pub fn tx(&mut self, queue: usize, packet: S::Packet, token: u32) {
        self.enqueue(queue, packet, Sender::Program { token });
    }

    pub(super) fn send_mgmt(&mut self, packet: S::Packet) {
        self.enqueue(MGMT_QUEUE, packet, Sender::Program { token: 0 });
    }

    pub(super) fn send_deauth(&mut self, packet: S::Packet) {
        self.enqueue(MGMT_QUEUE, packet, Sender::Deauth);
    }

    fn enqueue(&mut self, queue: usize, mut packet: S::Packet, sender: Sender) {
        *packet.user_mut() = match sender {
            Sender::Program { token } => [0, token],
            Sender::Deauth => [1, 0],
        };
        self.tx[queue].waiting.push(packet);
        self.kick(queue);
    }

    /// Gives waiting frames to the hardware while it has room.
    fn kick(&mut self, queue: usize) {
        while self.tx[queue].in_flight.is_none()
            && let Some((packet, sender)) = self.pop_tx(queue)
        {
            let location = self.write_frame(queue, packet.data());
            drop(packet);
            if let Some(location) = location {
                self.write(W_TXBUF_LOC1 + 4 * queue as u16, location);
                self.tx[queue].in_flight = Some(sender);
                self.report_tx(sender, MwlTxEvent::Queued, None);
            } else {
                self.report_tx(sender, MwlTxEvent::Dropped, None);
            }
        }
    }

    fn pop_tx(&mut self, queue: usize) -> Option<(S::Packet, Sender)> {
        let mut packet = self.tx[queue].waiting.pop()?;
        let sender = match *packet.user_mut() {
            [0, token] => Sender::Program { token },
            _ => Sender::Deauth,
        };
        Some((packet, sender))
    }

    /// Copies a frame to the packet RAM and returns its location, unless it is too large.
    fn write_frame(&self, queue: usize, frame: &[u8]) -> Option<u16> {
        let fc = WlanMacHdr::read(frame)?.fc;
        let is_encrypted = fc.has(FrameCtrl::WEP);
        let extra = if is_encrypted { WEP_IV_SIZE + WEP_ICV_SIZE } else { 0 };
        let size = frame.len() + extra;
        if size > self.layout.tx_size(queue) {
            return None;
        }

        let mut location = (self.layout.tx[queue] / 2) | LOC_BUSY;
        if fc.kind() == Some(WlanFrameType::Control) {
            location |= 1 << 13;
        } else if fc.kind() == Some(WlanFrameType::Management)
            && fc.subtype() == WlanMgmtType::ProbeResp as u32
        {
            location |= 1 << 12;
        }

        self.write(W_TXBUF_WR_ADDR, self.layout.tx[queue]);
        let mut header = [0; MwlDataTxHdr::SIZE];
        // Always 2 Mbps.
        MwlDataTxHdr { service_rate: 20, mpdu_len: (size + FCS_SIZE) as u16, ..Default::default() }
            .encode(&mut header);
        self.write_tx(&header);

        if is_encrypted {
            let (header, body) = frame.split_at(WlanMacHdr::SIZE);
            self.write_tx(header);
            let iv = self.read(W_RANDOM).wrapping_mul(0x101);
            // The top byte has the key ID, which is always 0.
            self.write_tx(&iv.to_le_bytes());
            self.write_tx(&(self.read(W_RANDOM) & 0xff).to_le_bytes());
            self.write_tx(body);
            // The hardware fills it in.
            self.write_tx(&[0; WEP_ICV_SIZE]);
        } else {
            self.write_tx(frame);
        }
        Some(location)
    }

    fn write_tx(&self, data: &[u8]) {
        let (halfwords, rest) = data.as_chunks();
        for bytes in halfwords {
            self.write(W_TXBUF_WR_DATA, u16::from_le_bytes(*bytes));
        }
        if let [byte] = rest {
            self.write(W_TXBUF_WR_DATA, (*byte).into());
        }
    }

    pub(super) fn end_tx(&mut self) {
        let mut finished = [false; NUM_TX_QUEUES];
        for queue in (0..NUM_TX_QUEUES).rev() {
            if self.read(W_TXBUF_LOC1 + 4 * queue as u16) & LOC_BUSY != 0 {
                continue;
            }
            let Some(sender) = self.tx[queue].in_flight.take() else {
                continue;
            };
            finished[queue] = true;

            let mut header = [0; MwlDataTxHdr::SIZE];
            for (offset, bytes) in (0..).step_by(2).zip(header.as_chunks_mut().0) {
                *bytes =
                    self.system.read_ram(u32::from(self.layout.tx[queue]) + offset).to_le_bytes();
            }
            let header = MwlDataTxHdr::decode(&header);
            let event = if header.status & 2 == 0 { MwlTxEvent::Done } else { MwlTxEvent::Error };
            self.report_tx(sender, event, Some(&header));
        }
        for queue in (0..NUM_TX_QUEUES).rev().filter(|i| finished[*i]) {
            self.kick(queue);
        }
    }

    pub(super) fn clear_tx_queue(&mut self, queue: usize) {
        let mut sender = self.tx[queue].in_flight.take();
        while let Some(dropped) = sender.or_else(|| self.pop_tx(queue).map(|(_, sender)| sender)) {
            // The network is already gone when this happens to a farewell.
            if let Sender::Program { token } = dropped {
                self.callbacks.tx(self, token, MwlTxEvent::Dropped, None);
            }
            sender = None;
        }
    }

    fn report_tx(&mut self, sender: Sender, event: MwlTxEvent, header: Option<&MwlDataTxHdr>) {
        match sender {
            Sender::Program { token } => self.callbacks.tx(self, token, event, header),
            Sender::Deauth => self.deauth_sent(event),
        }
    }
}
