// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Words that travel through the FIFO between the processors.
//!
//! A plain packet holds the channel in bits 0-4, the direction in bit 5 and 26 bits of data. An
//! extended packet uses channel 31, holds the real channel in bits 6-10, the number of extra
//! words minus one in bits 11-15 and 16 bits of data, and is followed by the extra words.

use crate::pxi::PxiChannel;

/// Most extra words that an extended packet can announce.
pub const MAX_EXTRA_WORDS: usize = 32;

/// First word of a message.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Packet(pub u32);

impl Packet {
    /// Builds a plain packet. Only the low 26 bits of `imm` are sent.
    #[doc(alias = "pxiMakePacket")]
    pub const fn new(ch: PxiChannel, response: bool, imm: u32) -> Self {
        Self(ch as u32 & 0x1f | (response as u32) << 5 | imm << 6)
    }

    /// Builds the header of an extended packet that is followed by `words` words (1 to 32).
    #[doc(alias = "pxiMakeExtPacket")]
    pub const fn extended(ch: PxiChannel, response: bool, words: usize, imm: u16) -> Self {
        Self(
            PxiChannel::Extended as u32
                | (response as u32) << 5
                | (ch as u32 & 0x1f) << 6
                | ((words as u32).wrapping_sub(1) & 0x1f) << 11
                | (imm as u32) << 16,
        )
    }

    pub const fn is_extended(self) -> bool {
        self.0 & 0x1f == PxiChannel::Extended as u32
    }

    /// Number of the channel, for both kinds of packet.
    #[doc(alias("pxiPacketGetChannel", "pxiExtPacketGetChannel"))]
    pub const fn channel(self) -> u32 {
        if self.is_extended() { self.0 >> 6 & 0x1f } else { self.0 & 0x1f }
    }

    #[doc(alias = "pxiPacketIsResponse")]
    pub const fn is_response(self) -> bool {
        self.0 >> 5 & 1 != 0
    }

    #[doc(alias = "pxiPacketIsRequest")]
    pub const fn is_request(self) -> bool {
        !self.is_response()
    }

    #[doc(alias("pxiPacketGetImmediate", "pxiExtPacketGetImmediate"))]
    pub const fn immediate(self) -> u32 {
        if self.is_extended() { self.0 >> 16 } else { self.0 >> 6 }
    }

    /// Number of words that follow. Plain packets have none.
    #[doc(alias = "pxiExtPacketGetNumWords")]
    pub const fn extra_words(self) -> u32 {
        if self.is_extended() { (self.0 >> 11 & 0x1f) + 1 } else { 0 }
    }
}

/// What the receiver has to do with a word from the FIFO.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Received {
    /// Pass `data` to the handler of the channel. The first word of an extended message carries
    /// the number of extra words in its top 6 bits.
    Request { channel: u32, data: u32 },
    /// Pass `data` to the thread that waits for a reply on the channel.
    Reply { channel: u32, data: u32 },
    /// The channel has no handler.
    Unhandled { channel: u32, data: u32 },
}

/// Splits the stream of received words into messages.
#[derive(Clone, Copy, Default, Debug)]
pub struct Receiver {
    remaining: u32,
    channel: u32,
    handled: bool,
}

impl Receiver {
    pub const fn new() -> Self {
        Self { remaining: 0, channel: 0, handled: false }
    }

    /// Classifies one word. `has_handler` tells whether a channel has a handler.
    pub fn push(&mut self, word: u32, has_handler: impl FnOnce(u32) -> bool) -> Received {
        if self.remaining != 0 {
            self.remaining -= 1;
            let channel = self.channel;
            return if self.handled {
                Received::Request { channel, data: word }
            } else {
                Received::Unhandled { channel, data: word }
            };
        }
        let packet = Packet(word);
        let channel = packet.channel();
        let words = packet.extra_words();
        let data = packet.immediate() | words << 26;
        if packet.is_response() {
            // The extra words of a reply have no receiver, so they are reported as unhandled.
            *self = Self { remaining: words, channel, handled: false };
            return Received::Reply { channel, data };
        }
        let handled = has_handler(channel);
        *self = Self { remaining: words, channel, handled };
        if handled {
            Received::Request { channel, data }
        } else {
            Received::Unhandled { channel, data }
        }
    }
}

/// Defines the messages of one channel: a type in the low bits and an immediate above it.
macro_rules! message {
    ($(#[$meta:meta])* $name:ident, $kind:ident, type $type_bits:literal, imm $imm_mask:expr) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub struct $name(pub u32);

        impl $name {
            pub const fn new(kind: $kind, imm: u32) -> Self {
                Self(kind as u32 & ((1 << $type_bits) - 1) | (imm & $imm_mask) << $type_bits)
            }

            pub const fn kind(self) -> Option<$kind> {
                $kind::from_raw(self.0 & ((1 << $type_bits) - 1))
            }

            pub const fn immediate(self) -> u32 {
                self.0 >> $type_bits & $imm_mask
            }
        }
    };
}

crate::c_enum! {
    pub enum BlkDevMsgType {
        IsPresent = 0,
        Init = 1,
        ReadSectors = 2,
        WriteSectors = 3,
        DumpDldi = 4,
        /// Sent by the ARM7.
        Removed = 0x1e,
        /// Sent by the ARM7.
        Inserted = 0x1f,
    }
}
message!(
    /// Block device message.
    BlkDevMsg, BlkDevMsgType, type 5, imm 0x7ff
);

crate::c_enum! {
    pub enum MicCmdType {
        SetCpuTimer = 0,
        SetDmaRate = 1,
        Start = 2,
        Stop = 3,
    }
}
message!(MicCmd, MicCmdType, type 3, imm u32::MAX >> 3);

/// Divider and timer value of [`MicCmdType::SetCpuTimer`] and [`MicCmdType::SetDmaRate`].
pub const fn mic_div_timer(div: u32, timer: u16) -> u32 {
    div & 3 | (timer as u32) << 2
}

pub const fn mic_start(is_16bit: bool, mode: u32) -> u32 {
    is_16bit as u32 | (mode & 3) << 1
}

crate::c_enum! {
    pub enum PmMsgType {
        GetBatteryState = 0,
        Sleep = 1,
        Wakeup = 2,
        ReadNvram = 3,
        MicSetAmp = 4,
        SetPowerLed = 5,
        SetMcPower = 6,
    }
}
message!(
    /// Power management message.
    PmMsg, PmMsgType, type 8, imm u32::MAX >> 8
);

pub const LIBNDS_FIFO_DATAMSG: u32 = 0 << 20;
pub const LIBNDS_FIFO_VALUE32: u32 = 1 << 20;
pub const LIBNDS_FIFO_ADDRESS: u32 = 2 << 20;
pub const LIBNDS_FIFO_SPECIAL: u32 = 3 << 20;

crate::c_enum! {
    pub enum ResetMsgType {
        Reset = 0x10,
        Abort = 0x20,
    }
}

/// Reset message in the format of the old libnds FIFO, which the homebrew menu expects.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ResetMsg(pub u32);

impl ResetMsg {
    pub const fn new(kind: ResetMsgType) -> Self {
        Self((kind as u32 & 0x7f) << 8 | LIBNDS_FIFO_SPECIAL)
    }

    pub const fn kind(self) -> Option<ResetMsgType> {
        ResetMsgType::from_raw(self.0 >> 8 & 0x7f)
    }
}

pub const SOUND_NUM_CREDITS: u32 = 32;
pub const SOUND_CREDIT_UPDATE_THRESHOLD: u32 = 4;

crate::c_enum! {
    pub enum SoundCmdType {
        Synchronize = 0,
        SetPower = 1,
        SetAutoUpdate = 2,
        SetChannelMask = 3,
        Start = 4,
        Stop = 5,
        PreparePcm = 6,
        PreparePsg = 7,
        SetVolume = 8,
        SetPan = 9,
        SetTimer = 10,
        SetDuty = 11,
        SetMixerVolume = 12,
        SetMixerConfig = 13,
        PrepareCap = 14,
        SetMixerSleep = 15,
    }
}

/// Sound command. Bit 7 asks the ARM7 to return the credits that it has consumed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SoundCmd(pub u32);

impl SoundCmd {
    pub const fn new(kind: SoundCmdType, update_credits: bool, imm: u32) -> Self {
        Self(kind as u32 & 0x7f | (update_credits as u32) << 7 | imm << 8)
    }

    pub const fn kind(self) -> Option<SoundCmdType> {
        SoundCmdType::from_raw(self.0 & 0x7f)
    }

    pub const fn updates_credits(self) -> bool {
        self.0 >> 7 & 1 != 0
    }

    pub const fn immediate(self) -> u32 {
        self.0 >> 8
    }
}

crate::c_enum! {
    pub enum SoundEventType {
        UpdateCredits = 0,
    }
}
message!(SoundEvent, SoundEventType, type 4, imm u32::MAX >> 4);

/// Arguments of [`SoundCmdType::PreparePcm`].
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct PreparePcm {
    /// Main RAM offset of the samples in words.
    pub sad: u32,
    pub mode: u32,
    pub vol: u32,
    pub start: bool,
    pub timer: u16,
    pub pnt: u16,
    /// Length in words.
    pub len: u32,
    pub vol_div: u32,
    pub fmt: u32,
    pub ch: u32,
}

impl PreparePcm {
    pub const fn encode(self) -> [u32; 3] {
        [
            self.sad & 0x3f_ffff
                | (self.mode & 3) << 22
                | (self.vol & 0x7f) << 24
                | (self.start as u32) << 31,
            self.timer as u32 | (self.pnt as u32) << 16,
            self.len & 0x3f_ffff
                | (self.vol_div & 3) << 22
                | (self.fmt & 3) << 24
                | (self.ch & 0xf) << 28,
        ]
    }

    pub const fn decode([a, b, c]: [u32; 3]) -> Self {
        Self {
            sad: a & 0x3f_ffff,
            mode: a >> 22 & 3,
            vol: a >> 24 & 0x7f,
            start: a >> 31 != 0,
            timer: b as u16,
            pnt: (b >> 16) as u16,
            len: c & 0x3f_ffff,
            vol_div: c >> 22 & 3,
            fmt: c >> 24 & 3,
            ch: c >> 28,
        }
    }
}

/// Arguments of [`SoundCmdType::PreparePsg`]. `ch` counts from the first PSG channel.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct PreparePsg {
    pub timer: u16,
    pub vol: u32,
    pub vol_div: u32,
    pub duty: u32,
    pub ch: u32,
    pub start: bool,
}

impl PreparePsg {
    pub const fn encode(self) -> u32 {
        self.timer as u32
            | (self.vol & 0x7f) << 16
            | (self.vol_div & 3) << 23
            | (self.duty & 7) << 25
            | (self.ch & 7) << 28
            | (self.start as u32) << 31
    }

    pub const fn decode(word: u32) -> Self {
        Self {
            timer: word as u16,
            vol: word >> 16 & 0x7f,
            vol_div: word >> 23 & 3,
            duty: word >> 25 & 7,
            ch: word >> 28 & 7,
            start: word >> 31 != 0,
        }
    }
}

/// Channels and capture units of [`SoundCmdType::Start`] and [`SoundCmdType::Stop`].
pub const fn sound_masks(channels: u16, captures: u32) -> u32 {
    channels as u32 | (captures & 3) << 16
}

pub const fn sound_volume(ch: u32, vol: u32, vol_div: u32) -> u32 {
    ch & 0xf | (vol & 0x7f) << 4 | (vol_div & 3) << 11
}

pub const fn sound_pan(ch: u32, pan: u32) -> u32 {
    ch & 0xf | (pan & 0x7f) << 4
}

pub const fn sound_timer(ch: u32, timer: u16) -> u32 {
    ch & 0xf | (timer as u32) << 4
}

pub const fn sound_duty(ch: u32, duty: u32) -> u32 {
    ch & 7 | (duty & 7) << 3
}

pub const fn sound_capture(cap: u32, config: u32) -> u32 {
    cap & 1 | (config & 0xf) << 1
}

pub const WLMGR_NUM_CREDITS: usize = 32;

crate::c_enum! {
    pub enum WlMgrCmdType {
        Start = 0,
        Stop = 1,
        StartScan = 2,
        Associate = 3,
        Disassociate = 4,
    }
}
message!(WlMgrCmd, WlMgrCmdType, type 5, imm u32::MAX >> 5);

use crate::wlmgr::WlMgrEvent;
message!(
    /// Event sent by the wireless manager on the ARM7.
    WlMgrEventMsg, WlMgrEvent, type 4, imm u32::MAX >> 4
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_match_the_wire_format() {
        let p = Packet::new(PxiChannel::Sound, false, 0x123_4567);
        assert_eq!(p.0, 6 | 0x123_4567 << 6);
        assert_eq!((p.channel(), p.immediate(), p.extra_words()), (6, 0x123_4567, 0));
        assert!(p.is_request());
        let p = Packet::new(PxiChannel::Power, true, 0x3ff_ffff);
        assert_eq!((p.0, p.is_response()), (0xffff_ffe1, true));

        let p = Packet::extended(PxiChannel::Mic, false, 32, 0xabcd);
        assert_eq!(p.0, 0xabcd_f9df);
        assert_eq!((p.channel(), p.immediate(), p.extra_words()), (7, 0xabcd, 32));
        assert_eq!(Packet::extended(PxiChannel::Mic, false, 1, 0).extra_words(), 1);
    }

    #[test]
    fn receiver_forwards_all_words_of_a_message() {
        let mut rx = Receiver::new();
        let header = Packet::extended(PxiChannel::Touch, false, 2, 0x55);
        let data = 0x55 | 2 << 26;
        assert_eq!(rx.push(header.0, |_| true), Received::Request { channel: 5, data });
        assert_eq!(rx.push(1, |_| false), Received::Request { channel: 5, data: 1 });
        assert_eq!(rx.push(2, |_| false), Received::Request { channel: 5, data: 2 });
        let reply = Packet::new(PxiChannel::Touch, true, 9);
        assert_eq!(rx.push(reply.0, |_| false), Received::Reply { channel: 5, data: 9 });
    }

    #[test]
    fn receiver_skips_the_data_of_unhandled_messages() {
        let mut rx = Receiver::new();
        let header = Packet::extended(PxiChannel::User0, false, 1, 0);
        assert!(matches!(rx.push(header.0, |_| false), Received::Unhandled { channel: 23, .. }));
        assert_eq!(rx.push(0xffff, |_| true), Received::Unhandled { channel: 23, data: 0xffff });
        let next = Packet::new(PxiChannel::User1, false, 4);
        assert_eq!(rx.push(next.0, |c| c == 24), Received::Request { channel: 24, data: 4 });
    }

    #[test]
    fn messages_round_trip() {
        let m = BlkDevMsg::new(BlkDevMsgType::Inserted, 0xfff);
        assert_eq!((m.0, m.kind(), m.immediate()), (0xffff, Some(BlkDevMsgType::Inserted), 0x7ff));
        assert_eq!(BlkDevMsg(5).kind(), None);
        let m = PmMsg::new(PmMsgType::SetMcPower, 1);
        assert_eq!((m.0, m.immediate()), (0x106, 1));
        assert_eq!(ResetMsg::new(ResetMsgType::Reset).0, 0x30_1000);
        assert_eq!(ResetMsg(0x30_2000).kind(), Some(ResetMsgType::Abort));
        let m = SoundCmd::new(SoundCmdType::SetPan, true, sound_pan(3, 64));
        assert_eq!((m.0, m.updates_credits()), (0x4_0389, true));
        let m = WlMgrEventMsg::new(WlMgrEvent::Disconnected, 7);
        assert_eq!((m.0, m.kind()), (0x73, Some(WlMgrEvent::Disconnected)));
    }

    #[test]
    fn sound_arguments_match_the_bitfield_order() {
        let pcm = PreparePcm {
            sad: 0x3f_ffff,
            mode: 1,
            vol: 0x7f,
            start: true,
            timer: 0x1234,
            pnt: 0x5678,
            len: 5,
            vol_div: 2,
            fmt: 1,
            ch: 15,
        };
        assert_eq!(pcm.encode(), [0xff7f_ffff, 0x5678_1234, 0xf180_0005]);
        assert_eq!(PreparePcm::decode(pcm.encode()), pcm);
        let psg = PreparePsg { timer: 0xabcd, vol: 1, vol_div: 3, duty: 4, ch: 5, start: true };
        assert_eq!(psg.encode(), 0xd981_abcd);
        assert_eq!(PreparePsg::decode(psg.encode()), psg);
        assert_eq!(sound_masks(0x8001, 3), 0x3_8001);
        assert_eq!(sound_volume(1, 2, 3), 0x1821);
        assert_eq!(sound_timer(2, 0xffff), 0xf_fff2);
        assert_eq!(sound_duty(7, 5), 0x2f);
        assert_eq!(sound_capture(1, 0xf), 0x1f);
        assert_eq!(mic_div_timer(3, 0x100), 0x403);
        assert_eq!(mic_start(true, 2), 5);
    }
}
