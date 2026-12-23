// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Host-target communication, which carries the messages of several services.
//!
//! Every message has a header. The chip may add records at the end that tell how much room it has
//! (credits), and what message comes next (lookahead).

use super::{
    Ar6kEndpoint, Device, ENABLED_INTS, Error, Events, INT_MBOX_DATA, System, padded_len,
    wmi::{handle_data, handle_event},
};
use crate::{
    netbuf::{NetBufPool, Packet},
    sdio::SDIO_BLOCK_SZ,
    tmio::Host,
    wire::{Wire, wire},
};
use core::ops::Range;

pub const AR6K_HTC_PROTOCOL_VER: u32 = 2;
pub const AR6K_HTC_MAX_PACKET_SZ: usize = 2048;

pub const AR6K_HTC_FLAG_NEED_CREDIT_UPDATE: u8 = 1 << 0;
pub const AR6K_HTC_FLAG_RECV_TRAILER: u8 = 1 << 1;

calico_abi::c_enum! {
    pub enum Ar6kHtcEndpointId {
        /// Always used for control messages
        Control = 0,
        First = 1,
        Last = 8,
        Count = 9,
    }
}

calico_abi::c_enum! {
    pub enum Ar6kHtcRecordId {
        Null = 0,
        Credit = 1,
        Lookahead = 2,
    }
}

calico_abi::c_enum! {
    pub enum Ar6kHtcCtrlMsgId {
        Ready = 1,
        ConnectService = 2,
        ConnectServiceReply = 3,
        SetupComplete = 4,
    }
}

calico_abi::c_enum! {
    pub enum Ar6kHtcSrvId {
        HtcControl = 0x0001,
        WmiControl = 0x0100,
        WmiDataBe = 0x0101,
        WmiDataBk = 0x0102,
        WmiDataVi = 0x0103,
        WmiDataVo = 0x0104,
    }
}

calico_abi::c_enum! {
    pub enum Ar6kHtcSrvStatus {
        Success = 0,
        NotFound = 1,
        Failed = 2,
        NoResources = 3,
        NoMoreEp = 4,
    }
}

pub const AR6K_HTC_CONN_FLAG_REDUCE_CREDIT_DRIBBLE: u16 = 1 << 2;
pub const AR6K_HTC_CONN_FLAG_THRESHOLD_0_25: u16 = 0 << 0;
pub const AR6K_HTC_CONN_FLAG_THRESHOLD_0_5: u16 = 1 << 0;
pub const AR6K_HTC_CONN_FLAG_THRESHOLD_0_75: u16 = 2 << 0;
pub const AR6K_HTC_CONN_FLAG_THRESHOLD_1: u16 = 3 << 0;

wire! {
    pub struct Ar6kHtcFrameHdr = 6 {
        pub endpoint_id: u8,
        pub flags: u8,
        /// Without this header.
        pub payload_len: u16,
        pub recv_trailer_len: u8,
        pub unused: u8,
    }

    pub struct Ar6kHtcRecordHdr = 2 {
        /// See [`Ar6kHtcRecordId`].
        pub record_id: u8,
        pub length: u8,
    }

    pub struct Ar6kHtcCreditReport = 2 {
        pub endpoint_id: u8,
        pub credits: u8,
    }

    pub struct Ar6kHtcLookaheadReport = 6 {
        pub pre_valid: u8,
        pub lookahead: [u8; 4],
        pub post_valid: u8,
    }

    pub struct Ar6kHtcCtrlMsgHdr = 2 {
        /// See [`Ar6kHtcCtrlMsgId`].
        pub id: u16,
    }

    #[doc(alias = "Ar6kHtcCtrlCmdReady")]
    pub struct Ar6kHtcCtrlMsgReady = 8 {
        pub hdr: Ar6kHtcCtrlMsgHdr,
        pub credit_count: u16,
        pub credit_size: u16,
        pub max_endpoints: u8,
        pub _pad: u8,
    }

    /// Extra data for the service may follow.
    pub struct Ar6kHtcCtrlCmdConnSrv = 8 {
        pub hdr: Ar6kHtcCtrlMsgHdr,
        pub service_id: u16,
        pub flags: u16,
        pub extra_len: u8,
        pub _pad: u8,
    }

    /// Extra data of the service may follow.
    pub struct Ar6kHtcCtrlCmdConnSrvReply = 10 {
        pub hdr: Ar6kHtcCtrlMsgHdr,
        pub service_id: u16,
        /// See [`Ar6kHtcSrvStatus`].
        pub status: u8,
        pub endpoint_id: u8,
        pub max_msg_size: u16,
        pub extra_len: u8,
        pub _pad: u8,
    }
}

/// Message size that the first word of a message announces, with the header.
fn message_len(lookahead: u32) -> usize {
    Ar6kHtcFrameHdr::SIZE + (lookahead >> 16) as usize
}

fn endpoint(lookahead: u32) -> usize {
    (lookahead & 0xff) as usize
}

/// Block for control messages during the setup.
#[repr(align(4))]
struct ControlBlock([u8; SDIO_BLOCK_SZ as usize]);

impl ControlBlock {
    const fn new() -> Self {
        Self([0; SDIO_BLOCK_SZ as usize])
    }
}

impl<S: System> Device<S> {
    fn bytes_to_credits(&self, size: usize) -> u32 {
        // Most messages need one or two, and the processor cannot divide.
        let size_per_credit = usize::from(self.credit_size);
        let mut credits = 1;
        let mut covered = size_per_credit;
        while covered < size {
            covered += size_per_credit;
            credits += 1;
        }
        credits
    }

    fn receive_control<T: Wire>(&self, id: Ar6kHtcCtrlMsgId) -> Result<T, Error> {
        let lookahead = self.poll_lookahead()?;
        let len = message_len(lookahead);
        let mut block = ControlBlock::new();
        if endpoint(lookahead) != Ar6kHtcEndpointId::Control as usize || len > block.0.len() {
            return Err(Error::Protocol);
        }
        self.receive_blocks(&mut block.0)?;
        let message = &block.0[Ar6kHtcFrameHdr::SIZE..];
        if u32::decode(&block.0) != lookahead || Ar6kHtcCtrlMsgHdr::decode(message).id != id as u16
        {
            return Err(Error::Protocol);
        }
        Ok(T::decode(message))
    }

    fn send_control<T: Wire>(&self, message: &T) -> Result<(), Error> {
        let mut block = ControlBlock::new();
        let header = Ar6kHtcFrameHdr {
            endpoint_id: Ar6kHtcEndpointId::Control as u8,
            // Unlike for other messages, this includes the header.
            payload_len: (Ar6kHtcFrameHdr::SIZE + T::SIZE) as u16,
            ..Default::default()
        };
        header.encode(&mut block.0);
        message.encode(&mut block.0[Ar6kHtcFrameHdr::SIZE..]);
        self.send_blocks(&block.0)
    }

    #[doc(alias = "ar6kHtcInit")]
    pub(super) fn htc_init(&mut self) -> Result<(), Error> {
        let ready: Ar6kHtcCtrlMsgReady = self.receive_control(Ar6kHtcCtrlMsgId::Ready)?;
        if ready.credit_size == 0 {
            return Err(Error::Protocol);
        }
        self.credit_size = ready.credit_size;
        self.system.set_credits(ready.credit_count.into());
        Ok(())
    }

    /// Connects to a service and returns its endpoint.
    #[doc(alias = "ar6kHtcConnectService")]
    pub(super) fn htc_connect_service(
        &mut self,
        service: Ar6kHtcSrvId,
        flags: u16,
    ) -> Result<u8, Error> {
        let hdr = Ar6kHtcCtrlMsgHdr { id: Ar6kHtcCtrlMsgId::ConnectService as u16 };
        let service_id = service as u16;
        self.send_control(&Ar6kHtcCtrlCmdConnSrv { hdr, service_id, flags, ..Default::default() })?;
        let reply: Ar6kHtcCtrlCmdConnSrvReply =
            self.receive_control(Ar6kHtcCtrlMsgId::ConnectServiceReply)?;
        if reply.service_id != service_id {
            return Err(Error::Protocol);
        }
        match Ar6kHtcSrvStatus::from_raw(reply.status.into()) {
            Some(Ar6kHtcSrvStatus::Success) => {}
            status => return Err(Error::Service(status.unwrap_or(Ar6kHtcSrvStatus::Failed))),
        }
        let max_msg_size = reply.max_msg_size;
        *usize::from(reply.endpoint_id)
            .checked_sub(1)
            .and_then(|i| self.endpoints.get_mut(i))
            .ok_or(Error::Protocol)? = Ar6kEndpoint { service_id, max_msg_size };
        self.max_msg_credits = self.max_msg_credits.max(self.bytes_to_credits(max_msg_size.into()));
        Ok(reply.endpoint_id)
    }

    #[doc(alias = "ar6kHtcSetupComplete")]
    pub(super) fn htc_setup_complete(&self) -> Result<(), Error> {
        self.send_control(&Ar6kHtcCtrlMsgHdr { id: Ar6kHtcCtrlMsgId::SetupComplete as u16 })
    }

    /// Adds the header to a message and sends it when the chip has room for it.
    pub(super) fn send_message(&self, endpoint: u8, packet: &mut S::Packet) -> Result<(), Error> {
        let payload_len = packet.data().len();
        let header = packet.push_header(Ar6kHtcFrameHdr::SIZE).ok_or(Error::InvalidPacket)?;
        header.fill(0);

        // DMA needs an aligned start, and reads whole blocks.
        let (pos, len) = packet.extent();
        let padded = padded_len(len);
        if pos % 4 != 0 || pos + padded > packet.storage().len() {
            packet.storage_mut().copy_within(pos..pos + len, 0);
            packet.set_extent(0, len);
        }
        let (pos, _) = packet.extent();
        if padded > packet.storage().len() || len > AR6K_HTC_MAX_PACKET_SZ {
            return Err(Error::InvalidPacket);
        }

        let left = self.system.take_credits(self.bytes_to_credits(len));
        let needs_update = endpoint == self.ctrl_endpoint || left < self.max_msg_credits;
        let flags = if needs_update { AR6K_HTC_FLAG_NEED_CREDIT_UPDATE } else { 0 };
        Ar6kHtcFrameHdr {
            endpoint_id: endpoint,
            flags,
            payload_len: payload_len as u16,
            ..Default::default()
        }
        .encode(packet.data_mut());
        self.send_blocks(&packet.storage()[pos..pos + padded])
    }
}

#[repr(align(4))]
struct WorkBuffer([u8; AR6K_HTC_MAX_PACKET_SZ]);

/// Reads the messages of the chip. Only one thread can do that.
pub struct Receiver {
    /// First word of the next message, or 0.
    lookahead: u32,
    /// Holds everything but data packets.
    buffer: WorkBuffer,
}

impl Default for Receiver {
    fn default() -> Self {
        Self::new()
    }
}

impl Receiver {
    #[doc(alias = "AR6K_WORK_BUF_SIZE")]
    pub const fn new() -> Self {
        Self { lookahead: 0, buffer: WorkBuffer([0; AR6K_HTC_MAX_PACKET_SZ]) }
    }

    /// Handles an interrupt of the card. Only acknowledge it if this succeeds.
    pub fn handle_irq<S: System>(
        &mut self,
        dev: &Device<S>,
        events: &mut impl Events<S::Packet>,
    ) -> Result<(), Error> {
        let regs = dev.irq_regs()?;
        let status = regs.host_int_status & ENABLED_INTS;
        if status & INT_MBOX_DATA != 0
            && let Some(lookahead) = regs.lookahead()
        {
            self.lookahead = lookahead;
            if lookahead == 0 {
                return Err(Error::Protocol);
            }
        }
        // The other ones report failures of the chip.
        if status & !INT_MBOX_DATA != 0 {
            return Err(Error::Protocol);
        }
        while self.lookahead != 0 {
            self.receive_message(dev, events)?;
        }
        Ok(())
    }

    fn receive_message<S: System>(
        &mut self,
        dev: &Device<S>,
        events: &mut impl Events<S::Packet>,
    ) -> Result<(), Error> {
        let lookahead = core::mem::take(&mut self.lookahead);
        let endpoint = endpoint(lookahead);
        let service = match endpoint.checked_sub(1) {
            None => Ar6kHtcSrvId::HtcControl as u16,
            Some(i) if endpoint < Ar6kHtcEndpointId::Last as usize => dev.endpoints[i].service_id,
            Some(_) => 0,
        };
        let service = Ar6kHtcSrvId::from_raw(service.into()).ok_or(Error::Protocol)?;
        let len = message_len(lookahead);
        if len > AR6K_HTC_MAX_PACKET_SZ {
            return Err(Error::Protocol);
        }
        let padded = padded_len(len);

        if matches!(service, Ar6kHtcSrvId::HtcControl | Ar6kHtcSrvId::WmiControl) {
            dev.receive_blocks(&mut self.buffer.0[..padded])?;
            let payload = self.parse_message(None, dev, lookahead, len)?;
            // Control messages only come during the setup.
            if service == Ar6kHtcSrvId::WmiControl && !payload.is_empty() {
                handle_event(dev, &self.buffer.0[payload], events);
            }
            return Ok(());
        }

        let mut packet = loop {
            match dev.system.alloc(0, len, NetBufPool::Rx) {
                Some(packet) => break packet,
                None => dev.host().sleep_us(1000),
            }
        };
        let storage = packet.storage_mut().get_mut(..padded).ok_or(Error::InvalidPacket)?;
        dev.receive_blocks(storage)?;
        let payload = self.parse_message(Some(&storage[..len]), dev, lookahead, len)?;
        packet.set_extent(payload.start, payload.len());
        if !payload.is_empty() {
            handle_data(packet, events);
        }
        Ok(())
    }

    /// Checks a message and its records. Returns where its payload is. Without a separate
    /// `message`, it is in the work buffer.
    fn parse_message<S: System>(
        &mut self,
        message: Option<&[u8]>,
        dev: &Device<S>,
        lookahead: u32,
        len: usize,
    ) -> Result<Range<usize>, Error> {
        let message = message.unwrap_or(&self.buffer.0[..len]);
        if u32::decode(message) != lookahead {
            return Err(Error::Protocol);
        }
        let header = Ar6kHtcFrameHdr::decode(message);
        let mut end = len;
        if header.flags & AR6K_HTC_FLAG_RECV_TRAILER != 0 {
            end = len
                .checked_sub(header.recv_trailer_len.into())
                .filter(|end| *end >= Ar6kHtcFrameHdr::SIZE)
                .ok_or(Error::Protocol)?;
            let (credits, next) = parse_trailer(&message[end..])?;
            if credits != 0 {
                dev.system.add_credits(credits);
            }
            self.lookahead = next.unwrap_or(self.lookahead);
        }
        Ok(Ar6kHtcFrameHdr::SIZE..end)
    }
}

/// Returns the credits and the lookahead in the records of a trailer.
fn parse_trailer(mut records: &[u8]) -> Result<(u32, Option<u32>), Error> {
    let mut credits = 0;
    let mut lookahead = None;
    while !records.is_empty() {
        let header = Ar6kHtcRecordHdr::read(records).ok_or(Error::Protocol)?;
        let (data, rest) = records[Ar6kHtcRecordHdr::SIZE..]
            .split_at_checked(header.length.into())
            .ok_or(Error::Protocol)?;
        records = rest;
        match Ar6kHtcRecordId::from_raw(header.record_id.into()) {
            Some(Ar6kHtcRecordId::Credit) => {
                let reports = data.as_chunks::<{ Ar6kHtcCreditReport::SIZE }>().0;
                credits += reports.iter().map(|[_, credits]| u32::from(*credits)).sum::<u32>();
            }
            Some(Ar6kHtcRecordId::Lookahead) => {
                let report = Ar6kHtcLookaheadReport::read(data).ok_or(Error::Protocol)?;
                if report.pre_valid ^ report.post_valid == 0xff {
                    lookahead = Some(u32::from_le_bytes(report.lookahead));
                }
            }
            Some(Ar6kHtcRecordId::Null) | None => {}
        }
    }
    Ok((credits, lookahead))
}
