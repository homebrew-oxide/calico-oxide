// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Tests against simulated hardware.

use super::*;
use crate::{
    netbuf::{NetBufPool, NetEtherType, Packet, fake::VecPacket},
    wlan::*,
};
use std::{
    boxed::Box,
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    sync::Mutex,
    vec,
    vec::Vec,
};

const AP: MacAddr = [2, 0, 0, 0, 0, 1];
const STATION: MacAddr = [0, 9, 0xbf, 1, 2, 3];

impl PacketQueue<VecPacket> for VecDeque<VecPacket> {
    const EMPTY: Self = Self::new();

    fn push(&mut self, packet: VecPacket) {
        self.push_back(packet);
    }

    fn pop(&mut self) -> Option<VecPacket> {
        self.pop_front()
    }

    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

struct Hardware {
    regs: RefCell<BTreeMap<u16, u16>>,
    ram: RefCell<Vec<u8>>,
    irq: RefCell<IrqState>,
    timers: RefCell<[Option<u32>; 2]>,
    log: RefCell<Vec<(u16, u16)>>,
}

impl Hardware {
    fn new() -> Self {
        Self {
            regs: RefCell::default(),
            ram: RefCell::new(vec![0; 0x2000]),
            irq: RefCell::default(),
            timers: RefCell::default(),
            log: RefCell::default(),
        }
    }

    fn reg(&self, reg: u16) -> u16 {
        self.regs.borrow().get(&reg).copied().unwrap_or(0)
    }
}

impl PacketAllocator for Hardware {
    type Packet = VecPacket;

    fn alloc(&self, headroom: usize, len: usize, _pool: NetBufPool) -> Option<VecPacket> {
        Some(VecPacket::new(headroom, &vec![0; len]))
    }
}

impl System for Hardware {
    type Queue = VecDeque<VecPacket>;

    fn read(&self, reg: u16) -> u16 {
        match reg {
            W_BB_BUSY | W_RF_BUSY => 0,
            W_BB_READ => 0x81,
            W_POWERSTATE => 0x200,
            W_RF_STATUS => 9,
            W_RF_PINS => 0x80,
            W_RANDOM => 0x7a5,
            W_RXBUF_RD_DATA => {
                let addr = self.reg(W_RXBUF_RD_ADDR);
                let is_gap = addr + 2 == MWL_MAC_RAM_SZ as u16;
                let next = if is_gap { self.reg(W_RXBUF_BEGIN) - 0x4000 } else { addr + 2 };
                self.regs.borrow_mut().insert(W_RXBUF_RD_ADDR, next);
                self.read_ram(addr.into())
            }
            _ => self.reg(reg),
        }
    }

    fn write(&self, reg: u16, value: u16) {
        self.log.borrow_mut().push((reg, value));
        let mut value = value;
        if reg == W_TXBUF_WR_DATA {
            let addr = self.reg(W_TXBUF_WR_ADDR);
            self.write_ram(addr.into(), value);
            self.regs.borrow_mut().insert(W_TXBUF_WR_ADDR, addr + 2);
        } else if reg == W_IF {
            value = self.reg(W_IF) & !value;
        }
        self.regs.borrow_mut().insert(reg, value);
    }

    fn read_ram(&self, offset: u32) -> u16 {
        u16::decode(&self.ram.borrow()[offset as usize..])
    }

    fn write_ram(&self, offset: u32, value: u16) {
        value.encode(&mut self.ram.borrow_mut()[offset as usize..]);
    }

    fn set_irq_enabled(&self, _enabled: bool) {}

    fn with_irq_state<R>(&self, f: impl FnOnce(&mut IrqState) -> R) -> R {
        f(&mut self.irq.borrow_mut())
    }

    fn wake(&self) {}
    fn sleep_us(&self, _us: u32) {}

    fn start_timer(&self, timer: Timer, us: u32) {
        self.timers.borrow_mut()[timer as usize] = Some(us);
    }

    fn stop_timer(&self, timer: Timer) {
        self.timers.borrow_mut()[timer as usize] = None;
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum Event {
    Bss(MacAddr, u8, u8),
    ScanEnd,
    Join(bool),
    Auth(u16),
    Assoc(u16),
    Lost(MwlStatus, u16),
    Data(Vec<u8>, u32),
    Tx(u32, MwlTxEvent),
}

#[derive(Default)]
struct Recorder(Mutex<Vec<Event>>);

impl Recorder {
    fn push(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }

    fn take(&self) -> Vec<Event> {
        core::mem::take(&mut self.0.lock().unwrap())
    }
}

impl Callbacks<Hardware> for Recorder {
    fn bss_info(&self, desc: &WlanBssDesc, _extra: &WlanBssExtra<'_>) {
        self.push(Event::Bss(desc.bssid, desc.channel, desc.rssi));
    }

    fn scan_end(&self, _dev: &mut Device<Hardware>) -> u32 {
        self.push(Event::ScanEnd);
        0
    }

    fn join_end(&self, _dev: &mut Device<Hardware>, ok: bool) {
        self.push(Event::Join(ok));
    }

    fn auth_end(&self, _dev: &mut Device<Hardware>, status: u16) {
        self.push(Event::Auth(status));
    }

    fn assoc_end(&self, _dev: &mut Device<Hardware>, status: u16) {
        self.push(Event::Assoc(status));
    }

    fn state_lost(&self, _dev: &mut Device<Hardware>, new_status: MwlStatus, reason: u16) {
        self.push(Event::Lost(new_status, reason));
    }

    fn receive(&self, _dev: &mut Device<Hardware>, mut packet: VecPacket) {
        wlan_to_dix(&mut packet).unwrap();
        self.push(Event::Data(packet.data().to_vec(), packet.user[0]));
    }

    fn tx(
        &self,
        _dev: &mut Device<Hardware>,
        token: u32,
        event: MwlTxEvent,
        header: Option<&MwlDataTxHdr>,
    ) {
        assert_eq!(header.is_some(), matches!(event, MwlTxEvent::Done | MwlTxEvent::Error));
        if token != 0 {
            self.push(Event::Tx(token, event));
        }
    }
}

fn device() -> (Device<Hardware>, &'static Recorder) {
    let recorder: &Recorder = Box::leak(Box::default());
    let mut dev = Device::new(Hardware::new(), recorder);
    let load = |out: &mut [u8; MWL_CALIB_NVRAM_MAX_SZ]| {
        *out = calib::tests::sample_v3();
        true
    };
    dev.load_calib(load).unwrap();
    dev.wake_up();
    dev.reset();
    dev.set_mode(MwlMode::Infra);
    (dev, recorder)
}

fn run(dev: &mut Device<Hardware>) {
    while dev.run_task() {}
}

/// Lets a timer expire that has to run for `us`.
fn expire(dev: &mut Device<Hardware>, timer: Timer, us: u32) {
    let timers = dev.system.timers.replace_with(|t| {
        let mut left = *t;
        left[timer as usize] = None;
        left
    });
    assert_eq!(timers[timer as usize], Some(us));
    handle_timer(&dev.system, timer);
    run(dev);
}

fn raise_irq(dev: &mut Device<Hardware>, irqs: u16) {
    dev.system.regs.borrow_mut().insert(W_IF, irqs);
    handle_irq(&dev.system);
    run(dev);
}

/// Puts a frame into the receive buffer.
fn inject(dev: &mut Device<Hardware>, status: u16, frame: &[u8]) {
    let header = MwlDataRxHdr {
        status,
        mpdu_len: frame.len() as u16,
        // 5, or 30 after the correction.
        rssi: 5 << 2,
        ..Default::default()
    };
    let mut bytes = vec![0; MwlDataRxHdr::SIZE];
    header.encode(&mut bytes);
    bytes.extend_from_slice(frame);
    bytes.resize(bytes.len().next_multiple_of(4), 0);

    let mut cursor = usize::from(dev.system.reg(W_RXBUF_WRCSR).max(dev.layout.rx / 2)) * 2;
    for byte in bytes {
        dev.system.ram.borrow_mut()[cursor] = byte;
        cursor += 1;
        if cursor == MWL_MAC_RAM_SZ as usize {
            cursor = dev.layout.rx.into();
        }
    }
    dev.system.regs.borrow_mut().insert(W_RXBUF_WRCSR, (cursor / 2) as u16);
    raise_irq(dev, W_IRQ_RX_END);
}

fn frame(kind: WlanFrameType, subtype: u32, flags: u16, body: &[u8]) -> Vec<u8> {
    let mut frame = vec![0; WlanMacHdr::SIZE];
    WlanMacHdr {
        fc: FrameCtrl::new(kind, subtype).with(flags),
        rx_addr: STATION,
        tx_addr: AP,
        xtra_addr: AP,
        ..Default::default()
    }
    .encode(&mut frame);
    frame.extend_from_slice(body);
    frame
}

fn mgmt(kind: WlanMgmtType, body: &[u8]) -> Vec<u8> {
    frame(WlanFrameType::Management, kind as u32, 0, body)
}

/// Beacon of an open network called "ap" on channel 6, with an interval of 100.
fn beacon() -> Vec<u8> {
    let mut body = vec![0; WlanBeaconHdr::SIZE];
    WlanBeaconHdr { timestamp: 250_000_u64.to_le_bytes(), interval: 100, capabilities: 1 }
        .encode(&mut body);
    body.extend_from_slice(&[0, 2, b'a', b'p', 1, 1, 0x82, 3, 1, 6, 5, 4, 0, 2, 0, 0]);
    body
}

/// Takes the frame that the hardware should send now, and finishes it.
fn sent(dev: &mut Device<Hardware>, queue: usize) -> Vec<u8> {
    let reg = W_TXBUF_LOC1 + 4 * queue as u16;
    let location = dev.system.reg(reg);
    assert_eq!(location, (dev.layout.tx[queue] / 2) | (1 << 15));
    let start = usize::from(dev.layout.tx[queue]);
    let header = MwlDataTxHdr::decode(&dev.system.ram.borrow()[start..]);
    assert_eq!(header.service_rate, 20);
    let start = start + MwlDataTxHdr::SIZE;
    let len = usize::from(header.mpdu_len) - 4;
    let frame = dev.system.ram.borrow()[start..start + len].to_vec();
    dev.system.regs.borrow_mut().insert(reg, location & 0x7fff);
    raise_irq(dev, W_IRQ_TX_END);
    frame
}

fn nothing_sent(dev: &Device<Hardware>) -> bool {
    (0..3).all(|queue| dev.system.reg(W_TXBUF_LOC1 + 4 * queue) >> 15 == 0)
}

fn bss() -> WlanBssDesc {
    let (desc, _) = wlan_parse_beacon(&beacon()).unwrap();
    WlanBssDesc { bssid: AP, ..desc }
}

const FROM_AP: u16 = 1 << 15;
const RX_MGMT: u16 = MwlRxType::IeeeMgmtOther as u16;
const RX_BEACON: u16 = MwlRxType::IeeeBeacon as u16;
const RX_DATA: u16 = MwlRxType::IeeeData as u16;

fn associate(dev: &mut Device<Hardware>, recorder: &Recorder) {
    dev.join_bss(&bss(), 2000).unwrap();
    run(dev);
    inject(dev, RX_BEACON | FROM_AP, &mgmt(WlanMgmtType::Beacon, &beacon()));
    assert_eq!(recorder.take(), [Event::Join(true)]);

    dev.authenticate(1000).unwrap();
    run(dev);
    let request = sent(dev, 1);
    assert_eq!(
        (request[0], &request[4..10], &request[24..]),
        (0xb0, &AP[..], &[0, 0, 1, 0, 0, 0][..])
    );
    inject(dev, RX_MGMT, &mgmt(WlanMgmtType::Auth, &[0, 0, 2, 0, 0, 0]));
    assert_eq!(recorder.take(), [Event::Auth(0)]);
    assert_eq!(dev.status(), MwlStatus::Class2);

    dev.associate(2000, false).unwrap();
    run(dev);
    let request = sent(dev, 1);
    // ESS without a short preamble, the listen interval, the SSID and two rates.
    assert_eq!(request[24..], [1, 0, 2, 0, 0, 2, b'a', b'p', 1, 2, 0x82, 0x84]);
    inject(dev, RX_MGMT, &mgmt(WlanMgmtType::AssocResp, &[1, 0, 0, 0, 1, 0xc0]));
    assert_eq!(recorder.take(), [Event::Assoc(0)]);
    assert_eq!(dev.status(), MwlStatus::Class3);
}

#[test]
fn setup() {
    let (dev, _) = device();
    let hw = &dev.system;
    assert_eq!((hw.reg(W_MACADDR_0), hw.reg(W_MACADDR_2)), (0x0900, 0x0302));
    assert_eq!(hw.reg(W_RF_CNT), 0x114);
    let log = hw.log.borrow();
    let rf: Vec<_> = log.iter().filter(|(reg, _)| *reg == W_RF_DATA1).map(|w| w.1).collect();
    assert_eq!(rf, [0x10, 0x120, 0x230, 0x10, 0x120, 0x230]);
    let bb: Vec<_> = log.iter().filter(|(reg, _)| *reg == W_BB_CNT).map(|w| w.1).collect();
    assert_eq!((bb.len(), bb[0], bb[0x68]), (0x69 + 2, 0x5000, 0x5068));
    // Preamble offset: 0x1514 + 0x202 - 0x6161 - 0x6060.
    assert_eq!((hw.reg(0x140), hw.reg(W_PREAMBLE)), (0x5555, 7));
    drop(log);

    dev.system.log.borrow_mut().clear();
    dev.set_channel(3);
    assert_eq!(
        dev.system.log.borrow()[1..5],
        [(W_BB_WRITE, 2), (W_BB_CNT, 0x5040), (W_BB_WRITE, 0x12), (W_BB_CNT, 0x5041),]
    );
    // Channels 0 and 14 are not enabled.
    dev.system.log.borrow_mut().clear();
    dev.set_channel(0);
    dev.set_channel(14);
    dev.set_channel(100);
    assert!(dev.system.log.borrow().is_empty());
}

#[test]
fn scans() {
    let (mut dev, recorder) = device();
    let mut filter = WlanBssScanFilter { channel_mask: 1 << 6 | 1 << 11, ..Default::default() };
    assert_eq!(dev.scan(&filter, 9), Err(Error::InvalidArgument));
    dev.scan(&filter, 105).unwrap();
    run(&mut dev);
    assert_eq!(dev.scan(&filter, 105), Err(Error::WrongState));
    inject(&mut dev, RX_BEACON, &mgmt(WlanMgmtType::Beacon, &beacon()));
    assert_eq!(recorder.take(), [Event::Bss(AP, 6, 30)]);
    expire(&mut dev, Timer::Timeout, 105_000);
    assert_eq!(recorder.take(), []);
    expire(&mut dev, Timer::Timeout, 105_000);
    assert_eq!(recorder.take(), [Event::ScanEnd]);
    assert!(nothing_sent(&dev));

    filter.target_ssid_len = 2;
    filter.target_ssid[..2].copy_from_slice(b"ap");
    filter.channel_mask = 1 << 1;
    dev.scan(&filter, 30).unwrap();
    run(&mut dev);
    for _ in 0..4 {
        let request = sent(&mut dev, 1);
        assert_eq!(
            (request[0], &request[4..10], &request[10..16]),
            (0x40, &MAC_BROADCAST[..], &STATION[..])
        );
        assert_eq!(request[24..], [0, 2, b'a', b'p', 1, 4, 0x82, 0x84, 0x8b, 0x96]);
        expire(&mut dev, Timer::Timeout, 7500);
    }
    assert_eq!(recorder.take(), [Event::ScanEnd]);
    assert!(nothing_sent(&dev));
}

#[test]
fn channel_order() {
    let mut mask = 0x3ffe;
    let mut channel = 16;
    let mut order = vec![];
    while mask != 0 {
        channel = mlme::next_channel(channel, mask);
        mask &= !(1 << channel);
        order.push(channel);
    }
    assert_eq!(order, [1, 6, 11, 2, 7, 12, 3, 8, 13, 4, 9, 5, 10]);
}

#[test]
fn connects_and_transfers_data() {
    let (mut dev, recorder) = device();
    associate(&mut dev, recorder);
    // The next beacon after 250 ms comes at 307.2 ms.
    assert_eq!((dev.system.reg(W_US_COMPARE0), dev.system.reg(W_US_COMPARE1)), (0xb001, 4));
    assert_eq!((dev.system.reg(W_LISTENINT), dev.system.reg(W_BEACONINT)), (2, 100));

    let mut packet = VecPacket::new(18, &[]);
    packet.push_back(&AP).unwrap();
    packet.push_back(&STATION).unwrap();
    packet.push_back(&crate::wire::Be16(NetEtherType::Arp as u16)).unwrap();
    packet.push_back(&[9, 8, 7]).unwrap();
    dev.dix_to_wlan(&mut packet).unwrap();
    dev.tx(0, packet.clone(), 5);
    dev.tx(0, packet, 6);
    assert_eq!(recorder.take(), [Event::Tx(5, MwlTxEvent::Queued)]);
    let data = sent(&mut dev, 0);
    assert_eq!(data[..2], [0x08, 0x01]);
    assert_eq!(data[24..], [0xaa, 0xaa, 3, 0, 0, 0, 8, 6, 9, 8, 7]);
    assert_eq!(recorder.take(), [Event::Tx(5, MwlTxEvent::Done), Event::Tx(6, MwlTxEvent::Queued)]);
    dev.system.write_ram(dev.layout.tx[0].into(), 2);
    sent(&mut dev, 0);
    assert_eq!(recorder.take(), [Event::Tx(6, MwlTxEvent::Error)]);
    dev.tx(0, VecPacket::new(0, &[0; 1600]), 7);
    assert_eq!(recorder.take(), [Event::Tx(7, MwlTxEvent::Dropped)]);

    // Enough frames to wrap around in the buffer.
    let body = [&[0xaa, 0xaa, 3, 0, 0, 0, 8, 0][..], &[0x5a; 1400]].concat();
    let data = frame(WlanFrameType::Data, 0, FrameCtrl::FROM_DS, &body);
    for _ in 0..10 {
        inject(&mut dev, RX_DATA | FROM_AP, &data);
        let [Event::Data(data, 30)] = &recorder.take()[..] else { panic!() };
        assert_eq!(
            (&data[..6], &data[6..12], &data[12..16]),
            (&STATION[..], &AP[..], &[8, 0, 0x5a, 0x5a][..])
        );
        assert_eq!(data.len(), 1414);
    }
    let null = frame(WlanFrameType::Data, WLAN_DATA_IS_NULL, FrameCtrl::FROM_DS, &[]);
    inject(&mut dev, RX_DATA | FROM_AP, &null);
    inject(&mut dev, RX_DATA | FROM_AP | 1 << 9, &data);
    assert_eq!(recorder.take(), []);
}

#[test]
fn shared_key_authentication() {
    let (mut dev, recorder) = device();
    let mut key = WlanAuthData::default();
    key.0[..4].copy_from_slice(&[1, 2, 3, 4]);
    dev.set_auth(WlanBssAuthType::Wep104, &key);
    assert_eq!(dev.system.reg(W_MODE_WEP) >> 3 & 7, 2);
    assert_eq!(dev.system.read_ram(0x1f60 + 0x20 + 0x60 + 2), 0x0403);

    dev.join_bss(&bss(), 2000).unwrap();
    inject(&mut dev, RX_BEACON | FROM_AP, &mgmt(WlanMgmtType::Beacon, &beacon()));
    dev.authenticate(1000).unwrap();
    run(&mut dev);
    assert_eq!(sent(&mut dev, 1)[24..], [1, 0, 1, 0, 0, 0]);
    for text in [0x11, 0x22] {
        let challenge = [&[1, 0, 2, 0, 0, 0, 16, 128][..], &[text; 128]].concat();
        inject(&mut dev, RX_MGMT, &mgmt(WlanMgmtType::Auth, &challenge));
        assert!(nothing_sent(&dev));
    }
    expire(&mut dev, Timer::Delay, 100_000);
    let answer = sent(&mut dev, 1);
    assert_eq!(answer[..2], [0xb0, 0x40]);
    // Random bytes and the key ID, the answer to the second challenge, and room for the checksum.
    assert_eq!(answer[24..38], [0xa5, 0xac, 0xa5, 0, 1, 0, 3, 0, 0, 0, 16, 128, 0x22, 0x22]);
    assert_eq!(answer[answer.len() - 5..], [0x22, 0, 0, 0, 0]);
    inject(&mut dev, RX_MGMT, &mgmt(WlanMgmtType::Auth, &[1, 0, 4, 0, 0, 0]));
    assert_eq!(recorder.take(), [Event::Join(true), Event::Auth(0)]);
}

#[test]
fn timeouts() {
    let (mut dev, recorder) = device();
    dev.join_bss(&bss(), 2000).unwrap();
    run(&mut dev);
    // Another network does not count.
    inject(&mut dev, RX_BEACON, &mgmt(WlanMgmtType::Beacon, &beacon()));
    expire(&mut dev, Timer::Timeout, 2_000_000);
    assert_eq!(recorder.take(), [Event::Join(false)]);
    assert_eq!(dev.authenticate(1000), Err(Error::WrongState));

    dev.join_bss(&bss(), 2000).unwrap();
    inject(&mut dev, RX_BEACON | FROM_AP, &mgmt(WlanMgmtType::Beacon, &beacon()));
    dev.authenticate(1000).unwrap();
    expire(&mut dev, Timer::Timeout, 1_000_000);
    assert_eq!(recorder.take(), [Event::Join(true), Event::Auth(16)]);
    assert_eq!(dev.associate(1000, true), Err(Error::WrongState));
}

#[test]
fn loses_the_network() {
    let (mut dev, recorder) = device();
    associate(&mut dev, recorder);
    inject(&mut dev, RX_MGMT, &mgmt(WlanMgmtType::Deauth, &[7, 0]));
    assert_eq!(recorder.take(), [Event::Lost(MwlStatus::Class1, 7)]);
    dev.stop();

    associate(&mut dev, recorder);
    for _ in 0..16 {
        raise_irq(&mut dev, W_IRQ_PRE_TBTT);
    }
    inject(&mut dev, RX_BEACON | FROM_AP, &mgmt(WlanMgmtType::Beacon, &beacon()));
    for _ in 0..16 {
        raise_irq(&mut dev, W_IRQ_PRE_TBTT);
    }
    assert_eq!(recorder.take(), []);
    raise_irq(&mut dev, W_IRQ_PRE_TBTT);
    assert_eq!(recorder.take(), [Event::Lost(MwlStatus::Class1, 1)]);
}

#[test]
fn leaves_the_network() {
    let (mut dev, recorder) = device();
    associate(&mut dev, recorder);
    dev.deauthenticate().unwrap();
    let frame = sent(&mut dev, 1);
    assert_eq!((frame[0], &frame[24..]), (0xc0, &[36, 0][..]));
    assert_eq!(recorder.take(), [Event::Lost(MwlStatus::Class1, 36)]);
    dev.stop();

    associate(&mut dev, recorder);
    dev.graceful_stop();
    assert_eq!(dev.status(), MwlStatus::Class3);
    sent(&mut dev, 1);
    assert_eq!(dev.status(), MwlStatus::Idle);
    assert_eq!(recorder.take(), []);

    associate(&mut dev, recorder);
    dev.tx(0, VecPacket::new(0, &[0; 30]), 1);
    dev.tx(0, VecPacket::new(0, &[0; 30]), 2);
    dev.stop();
    assert_eq!(
        recorder.take()[1..],
        [Event::Tx(1, MwlTxEvent::Dropped), Event::Tx(2, MwlTxEvent::Dropped)]
    );
    assert!(!dev.run_task());
}
