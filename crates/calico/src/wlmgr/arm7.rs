// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

use super::*;
use crate::{
    netbuf::{NetBuf, NetBufQueue},
    ntrwifi::{self, BssTable},
    pm::{self, EventHandler, PmEvent},
    pxi::{self, Channel},
    sync::Mailbox,
    system,
    thread::{self, SpawnError, Stack},
    twlwifi,
};
use calico_abi::{
    mm::{MM_MAINRAM, arm9::MM_DTCM},
    packet::{WLMGR_NUM_CREDITS, WlMgrCmd, WlMgrCmdType, WlMgrEventMsg},
};
use calico_hw::{cell::IrqCell, mem::Shared};

/// Commands or packets arrived.
const MAIL_WAKEUP: u32 = 1;
/// The hardware has to stop.
const MAIL_STOP: u32 = 2;
/// The rest of the word is a [`WlMgrEventMsg`].
const MAIL_EVENT: u32 = 3;

// The setup of the DSi hardware needs up to 2300 bytes when the compiler optimizes little.
static STACK: Stack<2560> = Stack::new();
static MAILBOX: Mailbox<8> = Mailbox::new();
static COMMANDS: Mailbox<WLMGR_NUM_CREDITS> = Mailbox::new();
static TX_QUEUE: IrqCell<NetBufQueue> = IrqCell::new(NetBufQueue::new());
static STATE: IrqCell<WlMgrState> = IrqCell::new(WlMgrState::Stopped);
static PM_HANDLER: EventHandler = EventHandler::new(&on_pm_event);

/// Drives the wireless hardware for the ARM9 in a thread of its own.
#[doc(alias = "wlmgrStartServer")]
pub fn start_server(thread_prio: u8) -> Result<(), SpawnError> {
    // The thread never ends, so nobody needs its handle.
    thread::spawn(&STACK, thread_prio, || Server { uses_dsi_hardware: false }.run()).map(drop)
}

fn state() -> WlMgrState {
    STATE.with(|s| *s)
}

fn send_event(event: WlMgrEventMsg) {
    pxi::send(Channel::WlMgr, event.0);
}

fn set_state(new: WlMgrState) {
    if STATE.with(|s| core::mem::replace(s, new)) != new {
        send_event(WlMgrEventMsg::new(WlMgrEvent::NewState, new as u32));
    }
}

/// One message is enough for everything that is waiting.
fn wake_server() {
    if MAILBOX.is_empty() {
        MAILBOX.try_send(MAIL_WAKEUP);
    }
}

fn on_command(data: u32) {
    COMMANDS.try_send(data);
    wake_server();
}

fn on_packet(data: u32) {
    // SAFETY: the ARM9 gave the packet away with this message.
    #[allow(unsafe_code)]
    let packet = unsafe { NetBuf::from_message(data) };
    TX_QUEUE.with(|queue| queue.push(packet));
    wake_server();
}

fn on_pm_event(event: PmEvent) {
    if event == PmEvent::OnWakeup || state() == WlMgrState::Stopped {
        return;
    }
    while !MAILBOX.try_send(MAIL_STOP) {
        thread::sleep_us(1000);
    }
    while state() != WlMgrState::Stopped {
        thread::sleep_us(1000);
    }
}

/// Lets the server handle an event of a driver.
fn post_event(event: WlMgrEvent, imm: u32) {
    MAILBOX.try_send(MAIL_EVENT | WlMgrEventMsg::new(event, imm).0 << 2);
}

fn on_scan_complete(_table: BssTable, count: usize) {
    post_event(WlMgrEvent::ScanComplete, count as u32);
}

fn on_assoc(ok: bool, reason: u16) {
    if ok {
        post_event(WlMgrEvent::NewState, WlMgrState::Associated as u32);
    } else {
        post_event(WlMgrEvent::Disconnected, reason.into());
    }
}

/// Gives a received packet to the ARM9.
fn receive(packet: NetBuf) {
    if state() == WlMgrState::Associated {
        pxi::send(Channel::NetBuf, packet.into_message());
    }
}

/// Whether the ARM9 passed the address of a `T` in main RAM.
fn is_valid<T>(addr: u32) -> bool {
    addr >= MM_MAINRAM
        && addr <= MM_DTCM - size_of::<T>() as u32
        && (addr as usize).is_multiple_of(align_of::<T>())
}

/// Copies data that the ARM9 passes by address.
fn read_arg<T: Copy + AnyBits>(addr: u32) -> Option<T> {
    // SAFETY: the address is in main RAM, and any bits are a valid `T`.
    #[allow(unsafe_code)]
    is_valid::<T>(addr).then(|| unsafe { Shared::at(addr) }.read())
}

/// Structures of integers.
trait AnyBits {}
impl AnyBits for WlanBssDesc {}
impl AnyBits for WlanBssScanFilter {}
impl AnyBits for WlanAuthData {}

struct Server {
    uses_dsi_hardware: bool,
}

impl Server {
    fn run(mut self) -> i32 {
        pxi::set_handler(Channel::NetBuf, Some(&on_packet));
        pxi::set_handler(Channel::WlMgr, Some(&on_command));
        pm::add_event_handler(&PM_HANDLER);
        loop {
            let mail = MAILBOX.recv();
            match mail & 3 {
                MAIL_STOP => self.stop(),
                MAIL_EVENT if state() as u32 >= WlMgrState::Idle as u32 => {
                    self.handle_event(WlMgrEventMsg(mail >> 2));
                }
                _ => {}
            }
            self.process_commands();
            self.send_packets();
        }
    }

    #[cold]
    #[inline(never)]
    fn handle_event(&self, event: WlMgrEventMsg) {
        match event.kind() {
            Some(WlMgrEvent::NewState) => {
                if let Some(new) = WlMgrState::from_raw(event.immediate()) {
                    set_state(new);
                }
            }
            Some(WlMgrEvent::ScanComplete | WlMgrEvent::Disconnected) => {
                send_event(event);
                set_state(WlMgrState::Idle);
            }
            _ => send_event(event),
        }
    }

    fn process_commands(&mut self) {
        while let Some(message) = COMMANDS.try_recv() {
            let words = (message >> 26) as usize;
            let command = WlMgrCmd(if words == 0 { message } else { message & 0x3ff_ffff });
            // No command has more than this, and the rest is dropped.
            let mut args = [0; 2];
            for i in 0..words {
                let word = COMMANDS.recv();
                if let Some(arg) = args.get_mut(i) {
                    *arg = word;
                }
            }
            if !self.run_command(command, args) {
                let id = message & 0x1f;
                send_event(WlMgrEventMsg::new(WlMgrEvent::CmdFailed, id));
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn run_command(&mut self, command: WlMgrCmd, args: [u32; 2]) -> bool {
        let old = state();
        let new = match (command.kind(), old) {
            (Some(WlMgrCmdType::Start), WlMgrState::Stopped) => {
                return self.start(command.immediate());
            }
            (Some(WlMgrCmdType::Stop), _) => {
                self.stop();
                return true;
            }
            (Some(WlMgrCmdType::StartScan), WlMgrState::Idle) => WlMgrState::Scanning,
            (Some(WlMgrCmdType::Associate), WlMgrState::Idle) => WlMgrState::Associating,
            (
                Some(WlMgrCmdType::Disassociate),
                WlMgrState::Associating | WlMgrState::Associated,
            ) => WlMgrState::Disassociating,
            _ => return false,
        };
        let ok = match new {
            WlMgrState::Scanning => self.start_scan(args[0]),
            WlMgrState::Associating => self.associate(args),
            _ => self.disassociate(),
        };
        if ok {
            set_state(new);
        }
        ok
    }

    fn start(&mut self, mode: u32) -> bool {
        self.uses_dsi_hardware = system::is_dsi_mode() && mode == WlMgrMode::Infrastructure as u32;
        pm::set_sleep_allowed(false);
        set_state(WlMgrState::Starting);
        let ok = if self.uses_dsi_hardware {
            twlwifi::init(receive).is_ok()
        } else {
            ntrwifi::init(receive).is_ok()
        };
        set_state(if ok { WlMgrState::Idle } else { WlMgrState::Stopped });
        if !ok {
            pm::set_sleep_allowed(true);
        }
        ok
    }

    #[cold]
    #[inline(never)]
    fn stop(&mut self) {
        if matches!(state(), WlMgrState::Stopped | WlMgrState::Starting) {
            return;
        }
        set_state(WlMgrState::Stopping);
        if self.uses_dsi_hardware {
            twlwifi::exit();
        } else {
            ntrwifi::exit();
        }
        set_state(WlMgrState::Stopped);
        pm::set_sleep_allowed(true);
    }

    fn start_scan(&self, addr: u32) -> bool {
        // The filter is at the start of the memory for the result.
        let Some(filter) = read_arg::<WlanBssScanFilter>(addr) else {
            return false;
        };
        if !is_valid::<[WlanBssDesc; ntrwifi::TABLE_LEN]>(addr) {
            return false;
        }
        // SAFETY: the ARM9 does not use the table before the scan ends or the hardware stops, and
        // the drivers give it up by then.
        #[allow(unsafe_code)]
        let table: BssTable = unsafe { &mut *(addr as usize as *mut _) };
        if self.uses_dsi_hardware {
            twlwifi::start_scan(table, &filter, on_scan_complete).is_ok()
        } else {
            ntrwifi::start_scan(table, &filter, on_scan_complete).is_ok()
        }
    }

    fn associate(&self, [bss, auth]: [u32; 2]) -> bool {
        let Some(bss) = read_arg::<WlanBssDesc>(bss) else {
            return false;
        };
        let auth = read_arg::<WlanAuthData>(auth);
        if self.uses_dsi_hardware {
            twlwifi::associate(&bss, auth.as_ref(), on_assoc).is_ok()
        } else {
            ntrwifi::associate(&bss, &auth.unwrap_or_default(), on_assoc).is_ok()
        }
    }

    fn disassociate(&self) -> bool {
        if self.uses_dsi_hardware {
            twlwifi::disassociate().is_ok()
        } else {
            ntrwifi::disassociate();
            true
        }
    }

    fn send_packets(&self) {
        // Packets without a connection are dropped.
        for packet in TX_QUEUE.with(NetBufQueue::take) {
            if state() != WlMgrState::Associated {
                continue;
            }
            if self.uses_dsi_hardware {
                let _ = twlwifi::tx(packet);
            } else {
                ntrwifi::tx(packet);
            }
        }
    }
}
