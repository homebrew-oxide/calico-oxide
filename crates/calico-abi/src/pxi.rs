// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

#[doc(alias = "PXI_SYNC_RECV")]
pub const fn pxi_sync_recv(n: u32) -> u32 {
    n & 0xF
}

#[doc(alias = "PXI_SYNC_SEND")]
pub const fn pxi_sync_send(n: u32) -> u32 {
    (n & 0xF) << 8
}

pub const PXI_SYNC_IRQ_SEND: u32 = 1 << 13;

pub const PXI_SYNC_IRQ_ENABLE: u32 = 1 << 14;

pub const PXI_CNT_SEND_EMPTY: u32 = 1 << 0;

pub const PXI_CNT_SEND_FULL: u32 = 1 << 1;

pub const PXI_CNT_SEND_IRQ: u32 = 1 << 2;

pub const PXI_CNT_SEND_CLEAR: u32 = 1 << 3;

pub const PXI_CNT_RECV_EMPTY: u32 = 1 << 8;

pub const PXI_CNT_RECV_FULL: u32 = 1 << 9;

pub const PXI_CNT_RECV_IRQ: u32 = 1 << 10;

pub const PXI_CNT_ERROR: u32 = 1 << 14;

pub const PXI_CNT_ENABLE: u32 = 1 << 15;

pub const PXI_FIFO_LEN_WORDS: u32 = 16;

pub const PXI_NO_REPLY: u32 = u32::MAX;

crate::c_enum! {
    pub enum PxiChannel {
        /// Reserved for future use
        Rsvd0 = 0,
        /// Reserved for power/environment management
        Power = 1,
        /// Reserved for block device access (DLDI, SD, eMMC)
        BlkDev = 2,
        /// Reserved for wireless management (DS/Mitsumi, DSi/Atheros)
        WlMgr = 3,
        /// Reserved for network interface (packet send/receive)
        NetBuf = 4,
        /// Reserved for touch screen control
        Touch = 5,
        /// Reserved for sound hardware access
        Sound = 6,
        /// Reserved for microphone access
        Mic = 7,
        /// Reserved for DSi camera access
        Camera = 8,
        /// Reserved for future use
        Rsvd9 = 9,
        /// Reserved for future use
        Rsvd10 = 0xa,
        /// Reserved for future use
        Rsvd11 = 0xb,
        /// Special channel used for ret2hbmenu
        Reset = 0xc,
        /// Reserved for future use
        Rsvd13 = 0xd,
        /// Reserved for future use
        Rsvd14 = 0xe,
        /// Reserved for future use
        Rsvd15 = 0xf,
        /// Reserved for future use
        Rsvd16 = 0x10,
        /// Reserved for future use
        Rsvd17 = 0x11,
        /// Reserved for future use
        Rsvd18 = 0x12,
        /// Reserved for future use
        Rsvd19 = 0x13,
        /// Reserved for future use
        Rsvd20 = 0x14,
        /// Reserved for future use
        Rsvd21 = 0x15,
        /// Reserved for future use
        Rsvd22 = 0x16,
        /// PXI channel available for users
        User0 = 0x17,
        /// PXI channel available for users
        User1 = 0x18,
        /// PXI channel available for users
        User2 = 0x19,
        /// PXI channel available for users
        User3 = 0x1a,
        /// PXI channel available for users
        User4 = 0x1b,
        /// PXI channel available for users
        User5 = 0x1c,
        /// PXI channel available for users
        User6 = 0x1d,
        /// PXI channel available for users
        User7 = 0x1e,
        /// Special channel used to send extended packets
        Extended = 0x1f,
    }
}
#[allow(non_upper_case_globals)]
impl PxiChannel {
    pub const Count: Self = Self::Extended;
}
