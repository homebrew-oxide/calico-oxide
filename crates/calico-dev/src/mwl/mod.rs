// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Mitsumi wireless hardware of the DS.
//!
//! The hardware receives and sends frames through a RAM of 8 KB, and leaves everything above that
//! to the driver. [`Device`] does its work in [`Device::run_task`], which a thread calls when the
//! interrupt handler asks for it.

use crate::{
    netbuf::{MacAddr, PacketAllocator},
    wire::Wire,
    wlan::{MAC_BROADCAST, WLAN_MAX_SSID_LEN, WlanAuthData, WlanBssAuthType},
};

mod calib;
mod irq;
mod mgmt;
mod mlme;
mod regs;
mod rx;
#[cfg(test)]
mod tests;
mod tx;

pub use calib::{
    BbRegs, Calib, CalibError, ChannelCalib, ChannelRegs, MWL_CALIB_NVRAM_MAX_SZ,
    MWL_CALIB_NVRAM_OFFSET, MwlCalibData,
};
pub use irq::{IrqState, Timer, handle_irq, handle_timer};
pub use mlme::{Callbacks, Error};
pub use regs::*;
pub use rx::{MwlDataRxHdr, MwlRxType, mwl_decode_rssi, wlan_to_dix};
pub use tx::{MwlDataTxHdr, MwlTxEvent, NUM_TX_QUEUES};

use calib::rf3_command;
use irq::Task;

calico_abi::c_enum! {
    #[derive(PartialOrd, Ord)]
    pub enum MwlMode {
        Test = 0,
        LocalHost = 1,
        LocalGuest = 2,
        Infra = 3,
    }
}

calico_abi::c_enum! {
    /// Relation to the network, in the terms of 802.11.
    #[derive(PartialOrd, Ord)]
    pub enum MwlStatus {
        Idle = 0,
        /// Class 1: not authenticated, not associated
        Class1 = 1,
        /// Class 2: authenticated, not associated
        Class2 = 2,
        /// Class 3: authenticated and associated
        Class3 = 3,
    }
}

/// Address of the packet RAM for the hardware.
pub const MWL_MAC_RAM: u32 = 0x4000;
/// Size of the packet RAM without [`mac_vars`].
pub const MWL_MAC_RAM_SZ: u32 = 0x2000 - mac_vars::SIZE;

/// Offsets of variables of the hardware after the packet RAM.
#[doc(alias = "MwlMacVars")]
pub mod mac_vars {
    pub const UNK_0X10: u32 = 0x10;
    pub const UNK_0X12: u32 = 0x12;
    pub const UNK_0X16: u32 = 0x16;
    pub const UNK_0X1E: u32 = 0x1e;
    /// Four keys of 32 bytes.
    pub const WEP_KEYS: u32 = 0x20;
    pub const SIZE: u32 = 0xa0;
}

/// What the driver needs from the system.
pub trait System: PacketAllocator + 'static {
    type Queue: PacketQueue<Self::Packet>;

    fn read(&self, reg: u16) -> u16;
    fn write(&self, reg: u16, value: u16);

    /// Accesses a halfword of the packet RAM.
    fn read_ram(&self, offset: u32) -> u16;
    fn write_ram(&self, offset: u32, value: u16);

    fn set_irq_enabled(&self, enabled: bool);

    /// Calls `f` with what the interrupt handlers share with the driver, while they are masked.
    fn with_irq_state<R>(&self, f: impl FnOnce(&mut IrqState) -> R) -> R;

    /// Lets the thread of the driver call [`Device::run_task`]. Interrupt handlers use this too.
    fn wake(&self);

    fn sleep_us(&self, us: u32);

    /// Calls [`handle_timer`] once after the given time. Starting a timer again replaces it.
    fn start_timer(&self, timer: Timer, us: u32);
    fn stop_timer(&self, timer: Timer);
}

/// List of packets.
pub trait PacketQueue<P> {
    const EMPTY: Self;

    fn push(&mut self, packet: P);
    fn pop(&mut self) -> Option<P>;
    fn is_empty(&self) -> bool;
}

/// Offsets of the buffers in the packet RAM.
#[derive(Clone, Copy, Debug)]
struct RamLayout {
    rx: u16,
    tx: [u16; NUM_TX_QUEUES],
}

impl RamLayout {
    const fn new(mode: MwlMode) -> Self {
        match mode {
            // The host also has room for a beacon at 0x238 and a command at 0.
            MwlMode::LocalHost => Self { rx: 0x10c4, tx: [0xaa0, 0x958, 0x334] },
            // The guest also has room for replies at 0x234 and 0.
            MwlMode::LocalGuest => Self { rx: 0xbfc, tx: [0x5d8, 0x490, 0x468] },
            MwlMode::Infra | MwlMode::Test => Self { rx: 0x794, tx: [0x170, 0x28, 0] },
        }
    }

    /// Room for a frame after its header.
    const fn tx_size(&self, queue: usize) -> usize {
        let end = if queue == 0 { self.rx } else { self.tx[queue - 1] };
        (end - self.tx[queue]) as usize - MwlDataTxHdr::SIZE
    }
}

/// Driver for the wireless hardware.
///
/// It only does something in [`Self::run_task`] and in the methods that start an operation.
/// [`Callbacks`] report the results.
pub struct Device<S: System> {
    system: S,
    callbacks: &'static dyn Callbacks<S>,
    calib: Calib,
    /// RF register 9 without the bits that depend on the channel.
    rf9: u32,
    mode: MwlMode,
    layout: RamLayout,
    wep_enabled: bool,
    bssid: MacAddr,
    ssid_len: usize,
    ssid: [u8; WLAN_MAX_SSID_LEN],
    rx_beacon: [u8; rx::BEACON_BUFFER_SIZE],
    rx_mgmt: S::Queue,
    rx_data: S::Queue,
    tx: [tx::TxQueue<S::Queue>; NUM_TX_QUEUES],
    scan: mlme::Scan,
    auth: mlme::Auth<S::Packet>,
    assoc: mlme::Assoc,
    loss: mlme::Loss,
    is_stopping: bool,
}

/// MAC registers that [`MwlCalibData::mac_reg_init`] has values for.
const CALIB_MAC_REGS: [u16; 16] = [
    0x146, 0x148, 0x14a, 0x14c, 0x120, 0x122, 0x154, 0x144, 0x132, 0x132, 0x140, 0x142, W_POWER_TX,
    0x124, 0x128, 0x150,
];

const MAC_INIT: [(u16, u16); 25] = [
    (W_MODE_RST, 0),
    (W_TXSTATCNT, 0),
    (0x00a, 0),
    (W_IE, 0),
    (W_IF, 0xffff),
    (0x254, 0),
    (W_TXBUF_RESET, 0xffff),
    (W_TXBUF_BEACON, 0),
    (W_LISTENINT, 1),
    (W_LISTENCOUNT, 0),
    (W_AID_FULL, 0),
    (W_AID_LOW, 0),
    (W_US_COUNTCNT, 0),
    (W_US_COMPARECNT, 0),
    (W_CMD_COUNTCNT, 1),
    (0x0ec, 0x3f03),
    (0x1a2, 1),
    (0x1a0, 0),
    (W_PRE_BEACON, 0x800),
    (W_PREAMBLE, 1),
    (0x0d4, 3),
    (0x0d8, 4),
    (W_RX_LEN_CROP, 0x602),
    (W_TXBUF_GAPDISP, 0),
    (0x130, 0x146),
];

/// Interrupts that every mode uses.
const BASE_IRQS: u16 = W_IRQ_RX_END | W_IRQ_TX_END | W_IRQ_RX_CNT_INC | W_IRQ_TX_ERR | W_IRQ_TBTT;

/// Makes the filter accept frames when the BSSID is a multicast address. Beacons of all networks
/// arrive either way.
const RXFILTER_ANY_BSSID: u16 = 0x400;

impl<S: System> Device<S> {
    /// Driver without calibration data. It can live in a static.
    pub const fn new(system: S, callbacks: &'static dyn Callbacks<S>) -> Self {
        Self {
            system,
            callbacks,
            calib: Calib::EMPTY,
            rf9: 0,
            mode: MwlMode::Test,
            layout: RamLayout::new(MwlMode::Test),
            wep_enabled: false,
            bssid: MAC_BROADCAST,
            ssid_len: 0,
            ssid: [0; WLAN_MAX_SSID_LEN],
            rx_beacon: [0; _],
            rx_mgmt: S::Queue::EMPTY,
            rx_data: S::Queue::EMPTY,
            tx: [const { tx::TxQueue::new(S::Queue::EMPTY) }; NUM_TX_QUEUES],
            scan: mlme::Scan::EMPTY,
            auth: mlme::Auth::EMPTY,
            assoc: mlme::Assoc::EMPTY,
            loss: mlme::Loss::EMPTY,
            is_stopping: false,
        }
    }

    pub fn system(&self) -> &S {
        &self.system
    }

    #[doc(alias = "mwlMlmeGetCallbacks")]
    pub fn set_callbacks(&mut self, callbacks: &'static dyn Callbacks<S>) {
        self.callbacks = callbacks;
    }

    /// Lets `read` copy the calibration data from [`MWL_CALIB_NVRAM_OFFSET`], which returns
    /// whether that worked, and checks it. Does nothing if there already is valid data.
    #[doc(alias = "mwlCalibLoad")]
    pub fn load_calib(
        &mut self,
        read: impl FnOnce(&mut [u8; MWL_CALIB_NVRAM_MAX_SZ]) -> bool,
    ) -> Result<(), CalibError> {
        if self.calib.is_loaded() { Ok(()) } else { self.calib.load(read) }
    }

    #[doc(alias = "mwlGetCalibData")]
    pub fn calib(&self) -> &Calib {
        &self.calib
    }

    pub fn mode(&self) -> MwlMode {
        self.mode
    }

    pub fn status(&self) -> MwlStatus {
        self.system.with_irq_state(|s| s.status)
    }

    pub fn bssid(&self) -> MacAddr {
        self.bssid
    }

    fn read(&self, reg: u16) -> u16 {
        self.system.read(reg)
    }

    fn write(&self, reg: u16, value: u16) {
        self.system.write(reg, value);
    }

    fn write_mac_var(&self, offset: u32, value: u16) {
        self.system.write_ram(MWL_MAC_RAM_SZ + offset, value);
    }

    fn bbp_read(&self, reg: u8) -> u16 {
        self.write(W_BB_CNT, 0x6000 | u16::from(reg));
        while self.read(W_BB_BUSY) & 1 != 0 {}
        self.read(W_BB_READ)
    }

    fn bbp_write(&self, reg: u8, value: u16) {
        self.write(W_BB_WRITE, value);
        self.write(W_BB_CNT, 0x5000 | u16::from(reg));
        while self.read(W_BB_BUSY) & 1 != 0 {}
    }

    fn rf_command(&self, command: u32) {
        self.write(W_RF_DATA1, command as u16);
        self.write(W_RF_DATA2, (command >> 16) as u16);
        while self.read(W_RF_BUSY) & 1 != 0 {}
    }

    fn init_rf(&mut self) {
        let calib = self.calib.header();
        let (values, _) = calib.mac_reg_init.as_chunks();
        for (reg, value) in CALIB_MAC_REGS.into_iter().zip(values) {
            self.write(reg, u16::from_le_bytes(*value));
        }
        let (bits, flag) = self.calib.rf_entry_format();
        self.write(W_RF_CNT, u16::from(bits) | u16::from(flag) << 8);

        let mut rf9 = self.rf9;
        for command in self.calib.rf_commands() {
            self.rf_command(command);
            if calib.rf_type != 3 && command >> 18 == 9 {
                rf9 = command & !0x7c00;
            }
        }
        self.rf9 = rf9;
    }

    /// Leaves the power saving mode after a reset of the console or [`Self::shut_down`].
    #[doc(alias = "mwlDevWakeUp")]
    pub fn wake_up(&mut self) {
        self.write(W_POWER_US, 0);
        self.system.sleep_us(8000);
        self.write(W_BB_POWER, 0);
        if self.calib.header().rf_type == 2 {
            let value = self.bbp_read(1);
            self.bbp_write(1, value & !0x80);
            self.bbp_write(1, value);
            self.system.sleep_us(40_000);
        }
        self.init_rf();
    }

    /// Sets the hardware up.
    #[doc(alias = "mwlDevReset")]
    pub fn reset(&mut self) {
        for (reg, value) in MAC_INIT {
            self.write(reg, value);
        }
        self.init_rf();
        let calib = self.calib.header();
        for (reg, value) in (0..).zip(calib.bb_reg_init.0) {
            self.bbp_write(reg, value.into());
        }

        self.write_mac_addr(W_MACADDR_0, calib.mac_addr);
        self.write(W_TX_RETRYLIMIT, 7);
        self.write(W_MODE_WEP, MwlMode::LocalGuest as u16 | 1 << 3 | 1 << 6);
        self.write(W_BEACONINT, 500);
        // The second antenna is not in use.
        self.write(0x290, 0);

        // Probably related to the timing of the PHY.
        self.write(0x124, 200);
        self.write(0x128, 2000);
        self.write(0x150, 0x202);
        self.set_preamble(true);

        // Carrier sense, and the threshold for the detection of energy.
        self.bbp_write(0x13, 0);
        self.bbp_write(0x35, 0x1f);
    }

    /// Turns the radio off.
    #[doc(alias = "mwlDevShutdown")]
    pub fn shut_down(&self) {
        if self.calib.header().rf_type == 2 {
            self.rf_command(0xc008);
        }
        self.bbp_write(0x1e, self.bbp_read(0x1e) | 0x3f);
        self.write(W_BB_POWER, 0x800d);
        self.write(W_POWER_US, 1);
    }

    fn write_mac_addr(&self, first_reg: u16, addr: MacAddr) {
        let (halfwords, _) = addr.as_chunks();
        for (reg, value) in (first_reg..).step_by(2).zip(halfwords) {
            self.write(reg, u16::from_le_bytes(*value));
        }
    }

    /// Does nothing if this console may not use the channel.
    #[doc(alias = "mwlDevSetChannel")]
    pub fn set_channel(&self, channel: u32) {
        let enabled =
            u32::from(self.calib.header().enabled_ch_mask).checked_shr(channel).unwrap_or(0);
        if enabled & 1 == 0 {
            return;
        }
        let Some(values) =
            channel.checked_sub(1).and_then(|channel| self.calib.channel(channel as usize))
        else {
            return;
        };

        let power_force = self.read(W_POWERFORCE);
        self.write(W_POWERFORCE, 0x8001);
        while self.read(W_POWERSTATE) >> 8 != 2 || !matches!(self.read(W_RF_STATUS), 0 | 9) {}

        match values {
            ChannelCalib::V3 { bb, rf } => {
                bb.iter().for_each(|(reg, value)| self.bbp_write(reg, value.into()));
                rf.iter().for_each(|(reg, value)| self.rf_command(rf3_command(reg, value)));
            }
            ChannelCalib::V2 { rf5, rf6, bb_1e, rf9_bits } => {
                self.rf_command(rf5);
                self.rf_command(rf6);
                if self.rf9 & 0x10000 == 0 {
                    self.bbp_write(0x1e, bb_1e.into());
                } else if self.rf9 & 0x8000 == 0 {
                    self.rf_command(self.rf9 | u32::from(rf9_bits & 0x1f) << 10);
                }
            }
        }

        self.write(W_POWERFORCE, power_force);
        self.write(0x048, 3);
    }

    /// Only works while the device is stopped.
    #[doc(alias = "mwlDevSetMode")]
    pub fn set_mode(&mut self, mode: MwlMode) {
        if self.status() == MwlStatus::Idle {
            self.mode = mode;
            self.system.with_irq_state(|s| s.mode = mode);
            self.layout = RamLayout::new(mode);
        }
    }

    /// Sets the network to listen to, or a multicast address for all.
    #[doc(alias = "mwlDevSetBssid")]
    pub fn set_bssid(&mut self, bssid: MacAddr) {
        self.bssid = bssid;
        self.write_mac_addr(W_BSSID_0, bssid);
        if self.status() != MwlStatus::Idle {
            let filter = self.read(W_RXFILTER) & !RXFILTER_ANY_BSSID;
            self.write(W_RXFILTER, filter | self.bssid_filter());
        }
    }

    fn accepts_any_bssid(&self) -> bool {
        self.bssid[0] & 1 != 0
    }

    fn bssid_filter(&self) -> u16 {
        if self.accepts_any_bssid() { RXFILTER_ANY_BSSID } else { 0 }
    }

    /// Longer SSIDs than [`WLAN_MAX_SSID_LEN`] are cut.
    #[doc(alias = "mwlDevSetSsid")]
    pub fn set_ssid(&mut self, ssid: &[u8]) {
        let ssid = &ssid[..ssid.len().min(WLAN_MAX_SSID_LEN)];
        self.ssid_len = ssid.len();
        self.ssid[..ssid.len()].copy_from_slice(ssid);
    }

    /// Chooses the preamble for frames at 2 Mbps.
    #[doc(alias = "mwlDevSetPreamble")]
    pub fn set_preamble(&self, is_short: bool) {
        let calib = self.calib.header();
        let base = u16::from_le_bytes([calib.mac_reg_init[20], calib.mac_reg_init[21]]);
        let offset = base.wrapping_add(0x202).wrapping_sub(0x6161);
        let preamble = self.read(W_PREAMBLE);
        if is_short {
            self.write(W_PREAMBLE, preamble | 6);
            self.write(0x140, offset.wrapping_sub(0x6060));
        } else {
            self.write(W_PREAMBLE, preamble & !6);
            self.write(0x140, offset);
        }
    }

    fn has_short_preamble(&self) -> bool {
        self.read(W_PREAMBLE) & 6 == 6
    }

    /// Sets the WEP key, or turns WEP off for other types. There is no support for WPA.
    #[doc(alias = "mwlDevSetAuth")]
    pub fn set_auth(&mut self, kind: WlanBssAuthType, data: &WlanAuthData) {
        let mut mode = self.read(W_MODE_WEP) & !(7 << 3);
        self.wep_enabled = kind.wep_key_len().is_some();
        if self.wep_enabled {
            mode |= (kind as u16) << 3;
            // All frames use the first slot, but the others may not stay empty.
            let (halfwords, _) = data.0[..16].as_chunks();
            for (offset, value) in (mac_vars::WEP_KEYS..).step_by(2).zip(halfwords) {
                for slot in 0..4 {
                    self.write_mac_var(offset + 0x20 * slot, u16::from_le_bytes(*value));
                }
            }
        }
        self.write(W_MODE_WEP, mode);
    }

    /// Starts to receive frames.
    #[doc(alias = "mwlDevStart")]
    pub fn start(&mut self) {
        self.stop();

        let (extra_irqs, extra_filter, extra_filter2) = match self.mode {
            MwlMode::Test => return,
            MwlMode::LocalHost => (W_IRQ_MP_END | W_IRQ_POST_TBTT, 1 << 8 | 1 << 9, 1 << 2),
            MwlMode::LocalGuest => (
                W_IRQ_RX_START | W_IRQ_TX_START | W_IRQ_POST_TBTT | W_IRQ_PRE_TBTT,
                1 << 7 | 1 << 8 | self.bssid_filter(),
                1 << 1,
            ),
            MwlMode::Infra => (W_IRQ_PRE_TBTT, self.bssid_filter(), 1 << 1),
        };
        self.system.set_irq_enabled(true);

        self.write(W_MODE_WEP, self.read(W_MODE_WEP) & !0x47 | self.mode as u16);
        self.write(W_WEP_CNT, 0x8000);
        self.write(W_POST_BEACON, 0xffff);
        self.write(W_AID_FULL, 0);
        self.write(W_AID_LOW, 0);
        self.write(W_POWER_TX, 0xf);
        if self.mode >= MwlMode::LocalGuest {
            self.write(W_TXREQ_SET, 0xd);
        }

        let ram_end = MWL_MAC_RAM as u16 + MWL_MAC_RAM_SZ as u16;
        self.write(W_RXCNT, 0x8000);
        self.write(W_RXBUF_BEGIN, MWL_MAC_RAM as u16 + self.layout.rx);
        self.write(W_RXBUF_WR_ADDR, self.layout.rx / 2);
        self.write(W_RXBUF_END, ram_end);
        self.write(W_RXBUF_READCSR, self.layout.rx / 2);
        self.write(W_RXBUF_GAP, ram_end - 2);
        self.write(W_RXCNT, 0x8001);
        self.write(0x24c, 0xffff);
        self.write(0x24e, 0xffff);
        for offset in
            [mac_vars::UNK_0X10, mac_vars::UNK_0X12, mac_vars::UNK_0X1E, mac_vars::UNK_0X16]
        {
            self.write_mac_var(offset, 0xffff);
        }
        self.write(W_IF, 0xffff);

        // The driver does not use the statistics.
        self.write(W_RXSTAT_OVF_IE, 0);
        self.write(W_RXSTAT_INC_IE, 0);
        self.write(W_TXSTATCNT, 0);
        self.write(0x00a, 0);

        self.write(W_IE, BASE_IRQS | extra_irqs);
        self.write(W_RXFILTER, 1 << 0 | extra_filter);
        self.write(W_RXFILTER2, 1 << 0 | 1 << 3 | extra_filter2);
        self.write(W_MODE_RST, 1);

        for reg in [W_US_COUNT0, W_US_COUNT1, W_US_COUNT2, W_US_COUNT3] {
            self.write(reg, 0);
        }
        self.write(W_US_COUNTCNT, 1);
        self.write(W_US_COMPARECNT, 1);

        self.system.with_irq_state(|s| s.status = MwlStatus::Class1);

        self.write(0x048, 0);
        // No power saving in multiplayer mode.
        self.write(W_POWER_TX, self.read(W_POWER_TX) & !2);
        self.write(0x048, 0);
        self.write(W_TXREQ_SET, 2);

        self.write(W_POWERFORCE, 0x8000);
        self.write(W_POWERSTATE, 2);
        while self.read(W_RF_PINS) & 0x80 == 0 {}
    }

    /// Stops at once, and drops what is left to send. No callback reports this, except
    /// [`Callbacks::tx`].
    #[doc(alias = "mwlDevStop")]
    pub fn stop(&mut self) {
        self.system.set_irq_enabled(false);
        self.write(W_IE, 0);
        self.write(W_MODE_RST, 0);
        self.write(W_US_COMPARECNT, 0);
        self.write(W_US_COUNTCNT, 0);
        self.write(W_TXSTATCNT, 0);
        self.write(0x00a, 0);
        self.write(W_TXBUF_BEACON, 0);
        self.write(W_TXREQ_RESET, 0xffff);
        self.write(W_TXBUF_RESET, 0xffff);

        self.system.stop_timer(Timer::Timeout);
        self.system.stop_timer(Timer::Delay);
        self.system.with_irq_state(IrqState::reset);
        self.is_stopping = false;
        self.auth.reply = None;
        self.clear_queues();
    }

    /// Tells the access point that the console leaves, and stops after that. The device may still
    /// run when this returns, until [`Self::status`] is [`MwlStatus::Idle`].
    #[doc(alias = "mwlDevGracefulStop")]
    pub fn graceful_stop(&mut self) {
        if self.deauthenticate().is_ok() {
            self.is_stopping = true;
        } else {
            self.stop();
        }
    }

    fn clear_queues(&mut self) {
        while self.rx_mgmt.pop().is_some() {}
        while self.rx_data.pop().is_some() {}
        for queue in 0..NUM_TX_QUEUES {
            self.clear_tx_queue(queue);
        }
    }

    /// Does the most urgent work. Returns `false` if there is none.
    pub fn run_task(&mut self) -> bool {
        let Some(task) = self.system.with_irq_state(IrqState::pop_task) else {
            return false;
        };
        match task {
            Task::TxEnd => self.end_tx(),
            Task::RxEnd => self.receive_frames(),
            Task::BeaconLost => self.beacon_lost(),
            Task::RxMgmt => self.handle_mgmt_frame(),
            Task::Mlme => self.run_mlme(),
            Task::RxData => self.handle_data_frame(),
        }
        true
    }

    fn push_task(&self, task: Task) {
        if self.system.with_irq_state(|s| s.push_task(task)) {
            self.system.wake();
        }
    }
}
