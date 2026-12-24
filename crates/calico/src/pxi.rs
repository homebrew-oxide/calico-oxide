// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Messages between the two processors.
//!
//! A message goes to a channel and carries 26 bits of data, or 16 bits and up to 32 more words.
//! Handlers receive it in interrupt mode. The first value they get for a message with extra words
//! has the number of those in its top 6 bits, and the words follow one by one.

use crate::{
    sync::{Mailbox, Mutex},
    thread::{WaitQueue, wait_irq},
};
use calico_abi::{irq::*, packet::*, pxi::*};
use calico_hw::{
    cell::IrqCell,
    cpu::IrqGuard,
    irq,
    kernel::RawMutex,
    mem::{Shared, TRANSFER},
    regs::*,
    shared_field,
};
use calico_sched::Match;

pub use calico_abi::{
    packet::{MAX_EXTRA_WORDS, Packet},
    pxi::{PXI_NO_REPLY, PxiChannel as Channel},
};

/// Receives the data of a channel in interrupt mode.
#[doc(alias = "PxiHandlerFn")]
pub trait Handler: Sync {
    fn handle(&self, data: u32);
}

impl<F: Fn(u32) + Sync> Handler for F {
    fn handle(&self, data: u32) {
        self(data);
    }
}

/// Messages that do not fit are dropped.
impl<const N: usize> Handler for Mailbox<N> {
    fn handle(&self, data: u32) {
        self.try_send(data);
    }
}

const CHANNELS: usize = Channel::Extended as usize;

struct ChannelState {
    handler: Option<&'static dyn Handler>,
    reply: u32,
    waiting: bool,
}

struct State {
    receiver: Receiver,
    channels: [ChannelState; CHANNELS],
    unhandled: Option<fn(Channel, u32)>,
}

static STATE: IrqCell<State> = IrqCell::new(State {
    receiver: Receiver::new(),
    channels: [const { ChannelState { handler: None, reply: PXI_NO_REPLY, waiting: false } };
        CHANNELS],
    unhandled: None,
});

static SEND: Mutex<()> = Mutex::new(());
static RECEIVE: [RawMutex; CHANNELS] = [const { RawMutex::new() }; CHANNELS];
static REPLIES: WaitQueue = WaitQueue::new();

fn masks() -> (Shared<u32>, Shared<u32>) {
    let arm9 = shared_field!(TRANSFER, arm9_pxi_mask);
    let arm7 = shared_field!(TRANSFER, arm7_pxi_mask);
    if cfg!(target_feature = "v5te") { (arm9, arm7) } else { (arm7, arm9) }
}

fn receive() {
    while REG_PXI_CNT.read() & PXI_CNT_RECV_EMPTY == 0 {
        let word = REG_PXI_RECV.read();
        let mut deliver = None;
        let mut unhandled = None;
        let mut reply = None;
        STATE.with(|s| {
            let State { receiver, channels, .. } = s;
            let has_handler =
                |ch: u32| channels.get(ch as usize).is_some_and(|c| c.handler.is_some());
            match receiver.push(word, has_handler) {
                Received::Request { channel, data } => {
                    let handler = channels.get(channel as usize).and_then(|c| c.handler);
                    deliver = handler.map(|h| (h, data));
                }
                Received::Reply { channel, data } => {
                    if let Some(c) = channels.get_mut(channel as usize).filter(|c| c.waiting) {
                        c.reply = data;
                        reply = Some(channel);
                    }
                }
                Received::Unhandled { channel, data } => {
                    unhandled =
                        s.unhandled.zip(Channel::from_raw(channel)).map(|(f, c)| (f, c, data));
                }
            }
        });
        if let Some((handler, data)) = deliver {
            handler.handle(data);
        }
        if let Some((f, channel, data)) = unhandled {
            f(channel, data);
        }
        if let Some(channel) = reply {
            REPLIES.unblock_one(Match::Value(channel));
        }
    }
}

pub(crate) fn init() {
    REG_PXI_CNT.modify(|v| v | PXI_CNT_SEND_IRQ | PXI_CNT_RECV_IRQ);
    REG_PXI_SYNC.write(PXI_SYNC_IRQ_ENABLE as u16);
    irq::set(IRQ_PXI_RECV, receive);
    irq::enable(IRQ_PXI_SEND | IRQ_PXI_RECV | IRQ_PXI_SYNC);
}

/// Sets the function that receives messages for channels without a handler.
pub fn set_unhandled(f: Option<fn(Channel, u32)>) {
    STATE.with(|s| s.unhandled = f);
}

/// Raises an interrupt on the other processor, which wakes [`wait_ping`] there.
#[doc(alias = "pxiPing")]
pub fn ping() {
    REG_PXI_SYNC.modify(|v| v | PXI_SYNC_IRQ_SEND as u16);
}

#[doc(alias = "pxiWaitForPing")]
pub fn wait_ping() {
    wait_irq(false, IRQ_PXI_SYNC);
}

/// Sets or removes the handler of a channel and tells the other processor.
///
/// # Panics
///
/// Panics for [`Channel::Extended`], which is not a real channel.
#[doc(alias = "pxiSetHandler")]
#[cold]
pub fn set_handler(channel: Channel, handler: Option<&'static dyn Handler>) {
    let _guard = IrqGuard::new();
    STATE.with(|s| s.channels[channel as usize].handler = handler);

    let (local, _) = masks();
    let old = local.read();
    let bit = 1 << channel as u32;
    let new = if handler.is_some() { old | bit } else { old & !bit };
    if new != old {
        local.write(new);
        ping();
    }
}

/// Puts the messages of a channel into a mailbox.
#[doc(alias = "pxiSetMailbox")]
pub fn set_mailbox<const N: usize>(channel: Channel, mailbox: &'static Mailbox<N>) {
    set_handler(channel, Some(mailbox));
}

/// Waits until the other processor handles a channel.
#[doc(alias = "pxiWaitRemote")]
pub fn wait_remote(channel: Channel) {
    let (_, remote) = masks();
    while remote.read() & 1 << channel as u32 == 0 {
        wait_ping();
    }
}

fn send_word(word: u32) {
    while REG_PXI_CNT.read() & PXI_CNT_SEND_FULL != 0 {
        wait_irq(false, IRQ_PXI_SEND);
    }
    REG_PXI_SEND.write(word);
}

/// Sends a packet with the extra words that its header announces.
#[doc(alias("pxiSendPacket", "pxiSendExtPacket"))]
pub fn send_packet(packet: Packet, data: &[u32]) {
    assert_eq!(packet.extra_words() as usize, data.len());
    let _lock = SEND.lock();
    send_word(packet.0);
    data.iter().copied().for_each(send_word);
}

/// Sends a message with 26 bits of data.
#[doc(alias = "pxiSend")]
pub fn send(channel: Channel, imm: u32) {
    send_packet(Packet::new(channel, false, imm), &[]);
}

/// Sends a message with 1 to 32 extra words.
#[doc(alias = "pxiSendWithData")]
pub fn send_with_data(channel: Channel, imm: u16, data: &[u32]) {
    send_packet(Packet::extended(channel, false, data.len(), imm), data);
}

/// Answers a message of [`send_and_receive`].
#[doc(alias = "pxiReply")]
pub fn reply(channel: Channel, imm: u32) {
    send_packet(Packet::new(channel, true, imm), &[]);
}

/// Reserves the replies of a channel for the current thread.
pub struct PendingReply {
    channel: usize,
    _not_send: core::marker::PhantomData<*mut ()>,
}

/// Announces that the current thread waits for a reply. Send the message after this.
#[doc(alias = "pxiBeginReceive")]
pub fn begin_receive(channel: Channel) -> PendingReply {
    let channel = channel as usize;
    RECEIVE[channel].lock();
    STATE.with(|s| {
        s.channels[channel].reply = PXI_NO_REPLY;
        s.channels[channel].waiting = true;
    });
    PendingReply { channel, _not_send: core::marker::PhantomData }
}

impl PendingReply {
    #[doc(alias = "pxiEndReceive")]
    pub fn wait(self) -> u32 {
        let _guard = IrqGuard::new();
        loop {
            let reply = STATE.with(|s| s.channels[self.channel].reply);
            if reply != PXI_NO_REPLY {
                return reply;
            }
            REPLIES.block(self.channel as u32);
        }
    }
}

impl Drop for PendingReply {
    fn drop(&mut self) {
        STATE.with(|s| s.channels[self.channel].waiting = false);
        let _ = RECEIVE[self.channel].unlock();
    }
}

/// Sends a message and waits for the reply.
#[doc(alias = "pxiSendAndReceive")]
pub fn send_and_receive(channel: Channel, imm: u32) -> u32 {
    let pending = begin_receive(channel);
    send(channel, imm);
    pending.wait()
}

/// Sends a message with extra words and waits for the reply.
#[doc(alias = "pxiSendWithDataAndReceive")]
pub fn send_with_data_and_receive(channel: Channel, imm: u16, data: &[u32]) -> u32 {
    let pending = begin_receive(channel);
    send_with_data(channel, imm, data);
    pending.wait()
}
