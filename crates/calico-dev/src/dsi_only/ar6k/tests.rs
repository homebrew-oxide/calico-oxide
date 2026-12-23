// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

use super::*;
use crate::{
    netbuf::{MacAddr, NetBufPool, Packet, fake::VecPacket},
    sdio::Manfid,
    tmio::{self, Data, Port, Response},
};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    vec,
    vec::Vec,
};

const HIA: u32 = 0x520000;
const MAC: MacAddr = [0, 0x23, 0xcc, 1, 2, 3];

/// Simulated chip with the registers of function 1.
#[derive(Default)]
struct Chip {
    memory: HashMap<u32, u32>,
    window_data: u32,
    read_addr: [u8; 4],
    write_addr: [u8; 4],
    irq_enable: Vec<u8>,
    runs_firmware: bool,
    answers: VecDeque<Vec<u8>>,
    /// Messages from the driver after the setup.
    received: Vec<Vec<u8>>,
}

fn htc(endpoint: u8, payload: &[u8], records: &[u8]) -> Vec<u8> {
    let flags = if records.is_empty() { 0 } else { AR6K_HTC_FLAG_RECV_TRAILER };
    let len = (payload.len() + records.len()) as u16;
    let mut out = vec![endpoint, flags, len as u8, (len >> 8) as u8, records.len() as u8, 0];
    out.extend_from_slice(payload);
    out.extend_from_slice(records);
    out
}

impl Chip {
    fn write(&mut self, addr: u32, data: &[u8]) {
        match addr {
            0x474 => self.window_data = u32::decode(data),
            0x478 | 0x479 => {
                let at = (addr - 0x478) as usize;
                self.write_addr[at..at + data.len()].copy_from_slice(data);
                if at == 0 {
                    let addr = u32::from_le_bytes(self.write_addr);
                    self.memory.insert(addr, self.window_data);
                    if addr == 0x4000 {
                        self.memory.insert(0x40c0, 2);
                        self.memory.remove(&(HIA + 0x58));
                    }
                }
            }
            0x47c | 0x47d => {
                let at = (addr - 0x47c) as usize;
                self.read_addr[at..at + data.len()].copy_from_slice(data);
            }
            0x418 => self.irq_enable = data.to_vec(),
            _ => {
                assert_eq!(addr as usize + data.len(), 0x1000);
                if self.runs_firmware { self.on_message(data) } else { self.on_bmi(data) }
            }
        }
    }

    fn on_bmi(&mut self, data: &[u8]) {
        let words: Vec<u32> = data.chunks(4).map(u32::decode).collect();
        match Ar6kBmiCommand::from_raw(words[0]) {
            Some(Ar6kBmiCommand::GetTargetInfo) => {
                self.answers.push_back(vec![0xff; 4]);
                self.answers.push_back(vec![12, 0, 0, 0]);
                self.answers.push_back(vec![0x88, 1, 0, 0x20, 2, 0, 0, 0]);
            }
            Some(Ar6kBmiCommand::WriteMemory) => {
                assert_eq!(words[2] as usize, data.len() - 12);
                self.memory.extend((words[1]..).step_by(4).zip(words[3..].iter().copied()));
            }
            Some(Ar6kBmiCommand::ReadMemory) => {
                let addrs = (words[1]..words[1] + words[2]).step_by(4);
                let bytes = addrs.flat_map(|a| self.memory.get(&a).unwrap_or(&0).to_le_bytes());
                self.answers.push_back(bytes.collect());
            }
            Some(Ar6kBmiCommand::WriteSocRegister) => {
                self.memory.insert(words[1], words[2]);
            }
            Some(Ar6kBmiCommand::Done) => {
                self.runs_firmware = true;
                self.memory.insert(HIA + 0x58, 1);
                self.answers.push_back(htc(0, &[1, 0, 10, 0, 128, 0, 8, 0], &[]));
            }
            command => panic!("{command:?}"),
        }
    }

    fn on_message(&mut self, data: &[u8]) {
        let header = Ar6kHtcFrameHdr::decode(data);
        if header.endpoint_id != 0 {
            let len = 6 + usize::from(header.payload_len);
            assert_eq!(data.len(), padded_len(len));
            self.received.push(data[..len].to_vec());
            return;
        }
        let message = Ar6kHtcCtrlCmdConnSrv::decode(&data[6..]);
        if message.hdr.id == Ar6kHtcCtrlMsgId::ConnectService as u16 {
            assert_eq!(header.payload_len, 14);
            let [low, high] = message.service_id.to_le_bytes();
            let reply = [3, 0, low, high, 0, low + 1, 0, 6, 0, 0];
            self.answers.push_back(htc(0, &reply, &[]));
        } else {
            assert_eq!((message.hdr.id, header.payload_len), (4, 8));
        }
    }

    fn read(&mut self, addr: u32, out: &mut [u8]) {
        match addr {
            0x450 => out.copy_from_slice(&[1, 0, 0, 0]),
            0x474 => {
                let value = self.memory.get(&u32::from_le_bytes(self.read_addr));
                value.unwrap_or(&0).encode(out);
            }
            0x400 => {
                let mut regs = Ar6kIrqProcRegs::default();
                if let Some(message) = self.answers.front() {
                    (regs.host_int_status, regs.rx_lookahead_valid) = (1, 1);
                    regs.rx_lookahead = u32::decode(message);
                }
                regs.encode(out);
            }
            _ => {
                assert_eq!(addr as usize + out.len(), 0x1000);
                let message = self.answers.pop_front().unwrap();
                out[..message.len()].copy_from_slice(&message);
            }
        }
    }
}

#[derive(Default)]
struct FakeSystem {
    chip: RefCell<Chip>,
    credits: Cell<u32>,
}

impl Host for FakeSystem {
    fn transact(&self, _: Port, _: u32, arg: u32, data: Data<'_>) -> Result<Response, tmio::Error> {
        let addr = arg >> 9 & 0x1ffff;
        match data {
            Data::None => {}
            Data::Read { buffer, .. } => self.chip.borrow_mut().read(addr, buffer),
            Data::Write { buffer, .. } => self.chip.borrow_mut().write(addr, buffer),
        }
        Ok(Response([0; 4]))
    }

    fn sleep_us(&self, _: u32) {}
}

impl PacketAllocator for FakeSystem {
    type Packet = VecPacket;

    fn alloc(&self, headroom: usize, len: usize, _: NetBufPool) -> Option<VecPacket> {
        Some(VecPacket::new(headroom, &vec![0xcc; len]))
    }
}

impl System for FakeSystem {
    type Host = Self;

    fn host(&self) -> &Self {
        self
    }

    fn take_credits(&self, needed: u32) -> u32 {
        self.credits.set(self.credits.get().checked_sub(needed).unwrap());
        self.credits.get()
    }

    fn add_credits(&self, credits: u32) {
        self.credits.update(|c| c + credits);
    }

    fn set_credits(&self, credits: u32) {
        self.credits.set(credits);
    }
}

#[derive(Default)]
struct Log {
    mac: MacAddr,
    channels: u32,
    networks: Vec<(MacAddr, Vec<u8>)>,
    scan_status: Option<i32>,
    connected: Vec<u8>,
    reason: u16,
    packets: Vec<VecPacket>,
}

impl Events<VecPacket> for Log {
    fn ready(&mut self, mac: MacAddr) {
        self.mac = mac;
    }

    fn channel_list(&mut self, mask: u32) {
        self.channels = mask;
    }

    fn bss_info(&mut self, info: &Ar6kWmiBssInfoHdr, body: &[u8]) {
        self.networks.push((info.bssid, body.to_vec()));
    }

    fn scan_complete(&mut self, status: i32) {
        self.scan_status = Some(status);
    }

    fn connected(&mut self, info: &Ar6kWmiEvtConnected, assoc_info: &[u8]) {
        self.connected = info.assoc_request_elements(assoc_info).unwrap().to_vec();
    }

    fn disconnected(&mut self, info: &Ar6kWmiEvtDisconnected) {
        self.reason = info.reason_ieee;
    }

    fn receive(&mut self, packet: VecPacket) {
        self.packets.push(packet);
    }
}

fn device() -> Device<FakeSystem> {
    let system = FakeSystem::default();
    // An earlier program left the firmware running.
    system.chip.borrow_mut().memory.insert(HIA + 0x58, 1);
    system.chip.borrow_mut().memory.insert(0x40ec, 0x0d00_0001);
    Device::init(system, Card::fake(Manfid { code: 0x0271, id: 0x0201 })).unwrap()
}

#[test]
fn starts_the_firmware() {
    let dev = device();
    assert_eq!(dev.chip_id(), 0x0d00_0001);
    assert_eq!(dev.target_info(), Ar6kBmiTargetInfo { target_ver: 0x2000_0188, target_type: 2 });
    assert_eq!((dev.credit_size, dev.max_msg_credits, dev.system.credits.get()), (128, 12, 10));
    assert_eq!((dev.ctrl_endpoint, dev.data_endpoints), (1, [5, 4, 2, 3]));
    let chip = dev.system.chip.borrow();
    let word = |addr| chip.memory[&addr];
    assert_eq!((word(HIA), word(HIA + 0x6c), word(HIA + 0x74)), (2, 128, 0x63));
    assert_eq!((word(0x4028), word(0x4020)), (5, 0));
    assert_eq!(chip.irq_enable, [0xd1, 0, 3, 1]);
}

#[test]
fn rejects_other_cards() {
    let card = Card::fake(Manfid { code: 0x0271, id: 0x0301 });
    let result = Device::init(FakeSystem::default(), card);
    assert_eq!(result.map(drop), Err(Error::UnknownCard));
}

#[test]
fn boot_loader_memory() {
    let mut dev = device();
    dev.system.chip.get_mut().runs_firmware = false;
    let data: Vec<u8> = (0..1000).map(|i| i as u8).collect();
    dev.bmi_write_memory(0x1000, &data).unwrap();
    let mut out = vec![0; 1000];
    dev.bmi_read_memory(0x1000, &mut out).unwrap();
    assert_eq!(out, data);
}

#[test]
fn commands() {
    let dev = device();
    dev.set_error_report_bitmask(0x7f).unwrap();
    dev.config_debug_module(u32::MAX, 0).unwrap();
    dev.set_channel_params(0, 1 << 1 | 1 << 13 | 1 << 31).unwrap();
    dev.set_frame_rate(4, 10, !(1 << 3)).unwrap();
    dev.set_bit_rate(Ar6kWmiBitRate::Auto, Ar6kWmiBitRate::Mbps1, Ar6kWmiBitRate::Mbps5_5).unwrap();
    dev.disconnect().unwrap();
    let sent = &dev.system.chip.borrow().received;
    // The endpoint, a request for a credit report and the size, then the command.
    assert_eq!(sent[0], [1, 1, 6, 0, 0, 0, 0x22, 0, 0x7f, 0, 0, 0]);
    assert_eq!(sent[1][6..], [0x2e, 0, 9, 0x20, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0]);
    assert_eq!(sent[2][6..], [0x11, 0, 0, 0, 2, 2, 0x6c, 9, 0xa8, 9]);
    assert_eq!(sent[3][6..], [0x48, 0, 1, 0xa4, 0xf7, 0xff]);
    assert_eq!(sent[4][6..], [0, 0xf0, 0xff, 0, 2]);
    assert_eq!(sent[5], [1, 1, 2, 0, 0, 0, 3, 0]);
    assert_eq!(dev.system.credits.get(), 4);
}

/// Lets the driver receive a message on an endpoint.
fn receive(dev: &Device<FakeSystem>, log: &mut Log, messages: &[Vec<u8>]) -> Result<(), Error> {
    dev.system.chip.borrow_mut().answers.extend(messages.iter().cloned());
    Receiver::new().handle_irq(dev, log)
}

#[test]
fn events() {
    let dev = device();
    let mut log = Log::default();
    dev.system.chip.borrow_mut().memory.insert(HIA, 0x1234);
    let mut ready = vec![1, 0x10];
    ready.extend(MAC);
    ready.push(2);
    receive(&dev, &mut log, &[htc(1, &ready, &[])]).unwrap();
    assert_eq!(log.mac, MAC);
    assert_eq!(dev.system.chip.borrow().memory[&0x1234], 2);

    let channels = [0x0e, 0, 0, 2, 0x6c, 9, 0xb4, 9];
    receive(&dev, &mut log, &[htc(1, &channels, &[])]).unwrap();
    assert_eq!(log.channels, 1 << 1 | 1 << 14);

    let mut info = vec![4, 0x10, 0x6c, 9, 1, 30, 0, 0];
    info.extend([7; 6]);
    info.extend([0; 4]);
    info.extend(b"beacon");
    receive(&dev, &mut log, &[htc(1, &info, &[])]).unwrap();
    assert_eq!(log.networks, [([7; 6], b"beacon".to_vec())]);

    receive(&dev, &mut log, &[htc(1, &[0x0a, 0x10, 0xff, 0xff, 0xff, 0xff], &[])]).unwrap();
    assert_eq!(log.scan_status, Some(-1));

    let mut connected = vec![2, 0x10];
    connected.extend([0; 16]);
    connected.extend([3, 6, 1]);
    connected.extend(b"bcn");
    connected.extend([0x31, 0, 10, 0, 48, 0, 99]);
    receive(&dev, &mut log, &[htc(1, &connected, &[])]).unwrap();
    assert_eq!(log.connected, [48, 0]);

    let disconnected = [3, 0x10, 15, 0, 1, 1, 1, 1, 1, 1, 4, 0];
    receive(&dev, &mut log, &[htc(1, &disconnected, &[])]).unwrap();
    assert_eq!(log.reason, 15);
    // Unknown and truncated events have no effect.
    receive(&dev, &mut log, &[htc(1, &[0x77, 0x77], &[])]).unwrap();
    receive(&dev, &mut log, &[htc(1, &[3, 0x10, 15], &[])]).unwrap();
}

#[test]
fn data_packets() {
    let dev = device();
    let mut log = Log::default();
    let credits = dev.system.credits.get();
    let mut snap = vec![0xf0, 0];
    snap.extend([1; 6]);
    snap.extend([2; 6]);
    snap.extend([0, 11, 0xaa, 0xaa, 3, 0, 0, 0, 8, 6]);
    snap.extend(b"arp");
    let second = htc(2, &snap, &[]);
    // The first message returns credits and announces the second one.
    let mut records = vec![1, 4, 2, 3, 1, 1, 2, 6, 0xaa];
    records.extend(&second[..4]);
    records.push(0x55);
    let mut dix = vec![40, 0];
    dix.extend([1; 12]);
    dix.extend([8, 0]);
    dix.extend(b"ip");
    receive(&dev, &mut log, &[htc(2, &dix, &records), second]).unwrap();
    assert_eq!(dev.system.credits.get(), credits + 4);
    assert_eq!((log.packets[0].data(), log.packets[0].user[0]), (&dix[2..], 40));
    assert_eq!(log.packets[1].user[0], 0);
    assert_eq!(&log.packets[1].data()[12..], b"\x08\x06arp");

    let mut packet = VecPacket::new(TX_HEADROOM, &dix[2..]);
    dev.send(&mut packet).unwrap();
    let sent = dev.system.chip.borrow().received[0].clone();
    assert_eq!(sent[..8], [2, 0, 26, 0, 0, 0, 0, 0]);
    assert_eq!(sent[20..], [0, 10, 0xaa, 0xaa, 3, 0, 0, 0, 8, 0, b'i', b'p']);
    let mut packet = VecPacket::new(TX_HEADROOM - 1, &dix[2..]);
    assert_eq!(dev.send(&mut packet), Err(Error::InvalidPacket));
    // Packets at odd positions move, because DMA cannot read them.
    let mut packet = VecPacket::new(TX_HEADROOM + 105, &[8; 14]);
    // With few credits left, the driver asks for a report.
    dev.system.set_credits(5);
    dev.send(&mut packet).unwrap();
    assert_eq!((packet.pos, packet.storage[1]), (0, AR6K_HTC_FLAG_NEED_CREDIT_UPDATE));
}

#[test]
fn rejects_bad_messages() {
    let dev = device();
    let mut log = Log::default();
    let mut check = |message: Vec<u8>| {
        let result = receive(&dev, &mut log, &[message]);
        dev.system.chip.borrow_mut().answers.clear();
        assert_eq!(result, Err(Error::Protocol));
    };
    check(htc(6, b"no service", &[]));
    check(htc(8, b"bad endpoint", &[]));
    check(htc(1, b"bad record", &[1, 3, 0]));
    check(vec![1, 0, 0xff, 0xff, 0, 0]);
    check(vec![1, AR6K_HTC_FLAG_RECV_TRAILER, 2, 0, 3, 0, 1, 1]);
    check(vec![0, 0, 0, 0, 0, 0]);
}
