// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

use super::*;
use crate::{
    netbuf::{self, HeapLayout, NetBuf, NetBufQueue},
    pxi::{self, Channel},
    sync::{Mailbox, Mutex},
    thread::{self, SpawnError, Stack},
};
use calico_abi::packet::{WlMgrCmd, WlMgrCmdType, WlMgrEventMsg};
use calico_dev::wlan::{WLAN_MAX_BSS_ENTRIES, wlan_calc_signal_strength};
use calico_hw::{
    cache,
    cell::IrqCell,
    mem::{CacheAligned, is_shared},
};

pub use calico_abi::wlmgr::arm9::WLMGR_DEFAULT_THREAD_PRIO;

const RSSI_SAMPLES: usize = 32;
/// Wakes the thread for new packets. No event looks like this.
const MAIL_PACKETS: u32 = u32::MAX;

/// Memory for the packets of both processors.
#[doc(alias = "WlMgrInitConfig")]
pub struct PacketMemory {
    memory: &'static mut [CacheAligned<[u8; 32]>],
    allocmap: u32,
}

/// The memory is too small.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TooSmall;

impl PacketMemory {
    /// Size of the smallest memory.
    #[doc(alias = "WLMGR_MIN_PACKET_MEM_SZ")]
    pub const MIN_SIZE: usize = HeapLayout::MIN_SIZE;

    /// Memory for more packets than the default. It has to be in main RAM.
    ///
    /// The bits of `allocmap` say what each buffer above the minimum is for: 1 for packets to send
    /// and 0 for packets to receive.
    ///
    /// # Panics
    ///
    /// Panics if the memory is in DTCM.
    pub fn new(
        memory: &'static mut [CacheAligned<[u8; 32]>],
        allocmap: u32,
    ) -> Result<Self, TooSmall> {
        assert!(is_shared(memory.as_ptr()), "the memory has to be in main RAM");
        if size_of_val(memory) < Self::MIN_SIZE {
            Err(TooSmall)
        } else {
            Ok(Self { memory, allocmap })
        }
    }
}

/// What happened to the wireless interface.
#[derive(Debug)]
pub enum Event {
    #[doc(alias = "WlMgrEvent_NewState")]
    NewState { new: WlMgrState, old: WlMgrState },
    /// The last command failed. [`take_scan_table`] returns the memory of a failed scan.
    #[doc(alias = "WlMgrEvent_CmdFailed")]
    CommandFailed(Option<Command>),
    /// The first `count` entries of the table are networks.
    #[doc(alias = "WlMgrEvent_ScanComplete")]
    ScanComplete { table: &'static mut ScanTable, count: usize },
    /// The interface left the network, or could not join it. The reason is a code of 802.11.
    #[doc(alias = "WlMgrEvent_Disconnected")]
    Disconnected { reason: u32 },
}

pub use calico_abi::packet::WlMgrCmdType as Command;

/// Memory for the result of a scan.
pub type ScanTable = CacheAligned<[WlanBssDesc; WLAN_MAX_BSS_ENTRIES]>;
const _: () = assert!(size_of::<ScanTable>() == 1600 && size_of::<WlanBssScanFilter>() <= 1600);

#[doc(alias = "WlMgrEventFn")]
pub type EventHandler = &'static (dyn Fn(Event) + Sync);
#[doc(alias = "WlMgrRawRxFn")]
pub type PacketHandler = &'static (dyn Fn(NetBuf) + Sync);

struct State {
    state: WlMgrState,
    command_failed: bool,
    on_event: Option<EventHandler>,
    on_packet: Option<PacketHandler>,
    /// Table that the ARM7 fills.
    scanning: Option<&'static mut ScanTable>,
    /// Table of a scan that did not work.
    unused: Option<&'static mut ScanTable>,
    rssi: [u8; RSSI_SAMPLES],
    next_rssi: usize,
}

static STATE: IrqCell<State> = IrqCell::new(State {
    state: WlMgrState::Stopped,
    command_failed: false,
    on_event: None,
    on_packet: None,
    scanning: None,
    unused: None,
    rssi: [0; _],
    next_rssi: 0,
});

static RX_QUEUE: IrqCell<NetBufQueue> = IrqCell::new(NetBufQueue::new());
static MAILBOX: Mailbox<16> = Mailbox::new();
static STACK: Stack<2048> = Stack::new();
static IS_RUNNING: Mutex<bool> = Mutex::new(false);

/// Network and key for the ARM7.
static ASSOC_ARGS: Mutex<CacheAligned<(WlanAuthData, WlanBssDesc)>> =
    Mutex::new(CacheAligned((WlanAuthData([0; _]), WlanBssDesc::EMPTY)));

/// Starts the thread that calls the handlers, and waits for the ARM7. Does nothing if it already
/// runs.
#[doc(alias = "wlmgrInit")]
pub fn init(packets: PacketMemory, thread_prio: u8) -> Result<(), SpawnError> {
    let mut is_running = IS_RUNNING.lock();
    if *is_running {
        return Ok(());
    }
    let thread = thread::create(&STACK, thread_prio, run)?;
    let PacketMemory { memory, allocmap } = packets;
    let layout = HeapLayout::new(size_of_val(memory), allocmap);
    netbuf::init_pools(memory, &layout.expect("the size was checked"));
    thread.thread().start();
    pxi::wait_remote(Channel::WlMgr);
    *is_running = true;
    Ok(())
}

/// Like [`init`], with 36 KB of memory for packets.
#[doc(alias("wlmgrInitDefault", "wlmgrGetDefaultConfig"))]
pub fn init_default() -> Result<(), SpawnError> {
    const LINES: usize = (HeapLayout::MIN_SIZE + 7 * (32 + 2048)) / 32;
    static MEMORY: Mutex<Option<&'static mut [CacheAligned<[u8; 32]>; LINES]>> = {
        static mut STORAGE: [CacheAligned<[u8; 32]>; LINES] = [CacheAligned([0; _]); LINES];
        let storage = &raw mut STORAGE;
        // SAFETY: only this reference to the memory exists.
        #[allow(unsafe_code)]
        Mutex::new(Some(unsafe { &mut *storage }))
    };
    match MEMORY.lock().take() {
        Some(memory) => {
            let packets = PacketMemory { memory, allocmap: 0b111 };
            init(packets, WLMGR_DEFAULT_THREAD_PRIO as u8)
        }
        None => Ok(()),
    }
}

fn on_packet(data: u32) {
    // SAFETY: the ARM7 gave the packet away with this message.
    #[allow(unsafe_code)]
    let packet = unsafe { NetBuf::from_message(data) };
    RX_QUEUE.with(|queue| queue.push(packet));
    // One message is enough for all packets that are waiting.
    if MAILBOX.is_empty() {
        MAILBOX.try_send(MAIL_PACKETS);
    }
}

fn run() -> i32 {
    pxi::set_handler(Channel::NetBuf, Some(&on_packet));
    pxi::set_mailbox(Channel::WlMgr, &MAILBOX);
    loop {
        let message = MAILBOX.recv();
        if message != MAIL_PACKETS {
            handle_event(WlMgrEventMsg(message));
        }
        for mut packet in RX_QUEUE.with(NetBufQueue::take) {
            let rssi = netbuf::Packet::user_mut(&mut packet)[0] as u8;
            let handler = STATE.with(|s| {
                s.rssi[s.next_rssi] = rssi;
                s.next_rssi = (s.next_rssi + 1) % RSSI_SAMPLES;
                s.on_packet
            });
            if let Some(handler) = handler {
                handler(packet);
            }
        }
    }
}

fn handle_event(message: WlMgrEventMsg) {
    let imm = message.immediate();
    let (handler, event) = STATE.with(|s| {
        let event = match message.kind() {
            Some(WlMgrEvent::NewState) => WlMgrState::from_raw(imm).map(|new| {
                if new == WlMgrState::Stopped && s.scanning.is_some() {
                    s.unused = s.scanning.take();
                }
                Event::NewState { new, old: core::mem::replace(&mut s.state, new) }
            }),
            Some(WlMgrEvent::CmdFailed) => {
                s.command_failed = true;
                let command = Command::from_raw(imm);
                if command == Some(Command::StartScan) {
                    s.unused = s.scanning.take();
                }
                Some(Event::CommandFailed(command))
            }
            Some(WlMgrEvent::ScanComplete) => s.scanning.take().map(|table| {
                let count = (imm as usize).min(WLAN_MAX_BSS_ENTRIES);
                Event::ScanComplete { table, count }
            }),
            Some(WlMgrEvent::Disconnected) => Some(Event::Disconnected { reason: imm }),
            None => None,
        };
        (s.on_event, event)
    });
    if let Some((handler, event)) = handler.zip(event) {
        handler(event);
    }
}

/// Sets the function that receives events, in the thread of this module.
#[doc(alias = "wlmgrSetEventHandler")]
pub fn set_event_handler(handler: Option<EventHandler>) {
    STATE.with(|s| s.on_event = handler);
}

/// Sets the function that receives Ethernet frames, in the thread of this module.
#[doc(alias = "wlmgrSetRawRxHandler")]
pub fn set_packet_handler(handler: Option<PacketHandler>) {
    STATE.with(|s| s.on_packet = handler);
}

#[doc(alias = "wlmgrGetState")]
pub fn state() -> WlMgrState {
    STATE.with(|s| s.state)
}

/// Average signal strength of the last packets, or 0 without a network.
#[doc(alias = "wlmgrGetRssi")]
pub fn rssi() -> u32 {
    STATE.with(|s| {
        if (s.state as u32) < WlMgrState::Associating as u32 {
            return 0;
        }
        s.rssi.iter().copied().map(u32::from).sum::<u32>() / RSSI_SAMPLES as u32
    })
}

/// Signal strength as a number of bars from 0 to 3.
#[doc(alias = "wlmgrGetSignalStrength")]
pub fn signal_strength() -> u32 {
    wlan_calc_signal_strength(rssi())
}

/// Whether the last command failed. Starting another one resets this.
#[doc(alias = "wlmgrLastCmdFailed")]
pub fn last_command_failed() -> bool {
    STATE.with(|s| s.command_failed)
}

fn send(command: Command, imm: u32, args: &[u32]) {
    STATE.with(|s| s.command_failed = false);
    let command = WlMgrCmd::new(command, imm).0;
    if args.is_empty() {
        pxi::send(Channel::WlMgr, command);
    } else {
        pxi::send_with_data(Channel::WlMgr, command as u16, args);
    }
}

/// Turns the hardware on. The console does not sleep until [`stop`].
#[doc(alias = "wlmgrStart")]
pub fn start(mode: WlMgrMode) {
    send(WlMgrCmdType::Start, mode as u32, &[]);
}

/// Leaves the network and turns the hardware off.
#[doc(alias = "wlmgrStop")]
pub fn stop() {
    send(Command::Stop, 0, &[]);
}

/// Looks for networks. [`Event::ScanComplete`] returns the table.
///
/// Without an SSID, this listens for 105 ms on each channel. It can miss an access point that sends
/// its beacons less often, so scan again if a network is not there.
///
/// Returns the table right away if a scan is still running.
#[doc(alias = "wlmgrStartScan")]
pub fn start_scan(
    table: &'static mut ScanTable,
    filter: &WlanBssScanFilter,
) -> Result<(), &'static mut ScanTable> {
    let addr = (&raw const *table) as usize as u32;
    if !is_shared(table) || STATE.with(|s| s.scanning.is_some()) {
        return Err(table);
    }
    // The table carries the filter to the ARM7.
    // SAFETY: the table is larger and aligned to 32 bytes, and all of its bits stay valid.
    #[allow(unsafe_code)]
    unsafe {
        (&raw mut *table).cast::<WlanBssScanFilter>().write(*filter);
    }
    cache::dcache_flush(table, size_of::<ScanTable>());
    STATE.with(|s| s.scanning = Some(table));
    send(Command::StartScan, 0, &[addr]);
    Ok(())
}

/// Returns the memory of a scan that failed or ended with [`stop`].
pub fn take_scan_table() -> Option<&'static mut ScanTable> {
    STATE.with(|s| s.unused.take())
}

/// Joins a network from the result of a scan. [`WlanBssDesc::with_auth_type`] has to choose how
/// before. Only open networks need no key.
///
/// The new state is [`WlMgrState::Associated`] when this worked.
#[doc(alias = "wlmgrAssociate")]
pub fn associate(bss: &WlanBssDesc, auth: Option<&WlanAuthData>) {
    let mut args = ASSOC_ARGS.lock();
    args.0 = (auth.copied().unwrap_or_default(), *bss);
    cache::dcache_flush(&raw const *args, size_of_val(&*args));
    let addr = |arg: *const ()| arg as usize as u32;
    let bss_addr = addr((&raw const args.0.1).cast());
    let auth_addr = auth.map_or(0, |_| addr((&raw const args.0.0).cast()));
    STATE.with(|s| {
        s.rssi = [bss.rssi; _];
        s.next_rssi = 0;
    });
    send(Command::Associate, 0, &[bss_addr, auth_addr]);
}

/// Leaves the network.
#[doc(alias = "wlmgrDisassociate")]
pub fn disassociate() {
    send(Command::Disassociate, 0, &[]);
}

/// Sends an Ethernet frame. It needs the headroom that `wlmgr_hdr_headroom_sz` in
/// [`EXTRA_INFO`](crate::env::EXTRA_INFO) says, otherwise the ARM7 drops it.
#[doc(alias = "wlmgrRawTx")]
pub fn send_packet(packet: NetBuf) {
    pxi::send(Channel::NetBuf, packet.into_message());
}
