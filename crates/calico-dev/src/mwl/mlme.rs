// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Finding, joining and leaving networks.
//!
//! The linker script of the ARM7 puts this module into main RAM. What faster modules call is not
//! inlined, so that it stays there.

use super::{Device, MwlDataTxHdr, MwlMode, MwlStatus, MwlTxEvent, System, irq::*, regs::*};
use crate::{netbuf::Packet, wlan::*};

/// Distance between channels that are scanned one after the other, so that they do not overlap.
const SCAN_SPACING: u32 = 5;
/// Bits of a mask of channels.
const NUM_CHANNELS: u32 = 16;

/// Status code of 802.11 for an authentication that timed out.
const STATUS_AUTH_TIMEOUT: u16 = 16;
const STATUS_UNSPECIFIED: u16 = 1;
/// Reason code for a station that leaves.
const REASON_LEAVING: u16 = 36;
const REASON_UNSPECIFIED: u16 = 1;

/// Some access points send two challenges in a row and only accept the answer to the second one.
/// So the answer waits a little.
const AUTH_ANSWER_DELAY_US: u32 = 100_000;

const MAX_LOST_BEACONS: u16 = 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// A timeout is too short, there is no channel to scan, or the SSID is too long.
    InvalidArgument,
    /// Another operation runs, or the status does not allow this one.
    WrongState,
    OutOfMemory,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::InvalidArgument => "invalid argument",
            Self::WrongState => "not possible in this state of the wireless hardware",
            Self::OutOfMemory => "no free packet",
        })
    }
}

impl core::error::Error for Error {}

/// Receives the results of operations.
///
/// Methods that get the device can start the next operation right away, or stop the device.
#[doc(alias = "MwlMlmeCallbacks")]
pub trait Callbacks<S: System>: Sync {
    /// The scan found a network.
    #[doc(alias = "onBssInfo")]
    fn bss_info(&self, _desc: &WlanBssDesc, _extra: &WlanBssExtra<'_>) {}

    /// The scan went through all channels. Returns a mask of channels to continue with, or 0.
    #[doc(alias = "onScanEnd")]
    fn scan_end(&self, _dev: &mut Device<S>) -> u32 {
        0
    }

    #[doc(alias = "onJoinEnd")]
    fn join_end(&self, _dev: &mut Device<S>, _ok: bool) {}

    /// `status` is a status code of 802.11, and 0 means success.
    #[doc(alias = "onAuthEnd")]
    fn auth_end(&self, _dev: &mut Device<S>, _status: u16) {}

    /// `status` is a status code of 802.11, and 0 means success.
    #[doc(alias = "onAssocEnd")]
    fn assoc_end(&self, _dev: &mut Device<S>, _status: u16) {}

    /// The access point went away or sent the console away. `reason` is a reason code of 802.11.
    #[doc(alias = "onStateLost")]
    fn state_lost(&self, _dev: &mut Device<S>, _new_status: MwlStatus, _reason: u16) {}

    /// Receives a data frame. The first user value has the signal strength.
    #[doc(alias = "maData")]
    fn receive(&self, _dev: &mut Device<S>, _packet: S::Packet) {}

    /// Something happened to a frame of [`Device::tx`]. The header comes from the hardware.
    /// Management frames of the driver use the token 0.
    #[doc(alias = "MwlTxCallback")]
    fn tx(
        &self,
        _dev: &mut Device<S>,
        _token: u32,
        _event: MwlTxEvent,
        _header: Option<&MwlDataTxHdr>,
    ) {
    }
}

/// Ignores everything.
impl<S: System> Callbacks<S> for () {}

pub(super) struct Scan {
    /// The mask has the channels that are left.
    filter: WlanBssScanFilter,
    channel: u32,
    dwell_us: u32,
    update_period_us: u32,
    elapsed_us: u32,
}

impl Scan {
    pub const EMPTY: Self = Self {
        filter: WlanBssScanFilter {
            channel_mask: 0,
            target_bssid: MAC_BROADCAST,
            target_ssid_len: 0,
            target_ssid: [0; WLAN_MAX_SSID_LEN],
        },
        channel: NUM_CHANNELS,
        dwell_us: 0,
        update_period_us: 0,
        elapsed_us: 0,
    };

    /// Active scans send requests.
    fn is_active(&self) -> bool {
        self.filter.target_ssid_len != 0
    }
}

pub(super) struct Auth<P> {
    /// Next frame to send.
    pub reply: Option<P>,
    status: u16,
}

impl<P> Auth<P> {
    pub const EMPTY: Self = Self { reply: None, status: 0 };
}

pub(super) struct Assoc {
    status: u16,
    fake_cck_rates: bool,
}

impl Assoc {
    pub const EMPTY: Self = Self { status: 0, fake_cck_rates: false };
}

pub(super) struct Loss {
    reason: u16,
    new_status: MwlStatus,
}

impl Loss {
    pub const EMPTY: Self = Self { reason: 0, new_status: MwlStatus::Class1 };
}

/// Picks the channel after `channel` from a mask that is not empty.
pub(super) fn next_channel(channel: u32, mask: u32) -> u32 {
    let above = mask & u32::MAX.checked_shl(channel + SCAN_SPACING).unwrap_or(0);
    (if above != 0 { above } else { mask }).trailing_zeros()
}

impl<S: System> Device<S> {
    fn set_mlme(&self, state: MlmeState) -> bool {
        let ok = self.system.with_irq_state(|s| s.set_mlme(state));
        self.system.wake();
        ok
    }

    fn start_timer(&self, timer: Timer, us: u32, target: MlmeState) {
        self.system.with_irq_state(|s| s.timer_targets[timer as usize] = target);
        self.system.start_timer(timer, us);
    }

    fn set_status(&self, status: MwlStatus) {
        self.system.with_irq_state(|s| s.status = status);
    }

    fn has_beacon_sync(&self) -> bool {
        self.system.with_irq_state(|s| s.has_beacon_sync)
    }

    /// Reserves the device for a new operation.
    fn prepare(&self) -> Result<(), Error> {
        if self.set_mlme(MlmeState::Preparing) { Ok(()) } else { Err(Error::WrongState) }
    }

    /// Scans and joins need a device without a network.
    fn prepare_unjoined(&self) -> Result<(), Error> {
        let status = self.status();
        let is_unjoined = matches!(status, MwlStatus::Idle | MwlStatus::Class1);
        if self.mode < MwlMode::LocalGuest || !is_unjoined || self.has_beacon_sync() {
            return Err(Error::WrongState);
        }
        if status == MwlStatus::Idle { Ok(()) } else { self.prepare() }
    }

    fn start_if_idle(&mut self) {
        if self.status() == MwlStatus::Idle {
            self.start();
        }
    }

    #[inline(never)]
    pub(super) fn report_bss(&self, desc: &WlanBssDesc, extra: &WlanBssExtra<'_>) {
        if !self.scan.is_active() || self.scan.filter.ssid() == Some(desc.ssid()) {
            self.callbacks.bss_info(desc, extra);
        }
    }

    /// Looks for networks, and stays on each channel for `dwell_ms`.
    #[doc(alias = "mwlMlmeScan")]
    pub fn scan(&mut self, filter: &WlanBssScanFilter, dwell_ms: u32) -> Result<(), Error> {
        let channel_mask = filter.channel_mask & u32::from(self.calib.header().enabled_ch_mask);
        if dwell_ms < 10 || channel_mask == 0 || filter.ssid().is_none() {
            return Err(Error::InvalidArgument);
        }
        self.prepare_unjoined()?;

        self.set_bssid(filter.target_bssid);
        // Requests go out at 1 Mbps.
        self.set_preamble(filter.target_ssid_len == 0);
        self.start_if_idle();
        self.scan = Scan {
            filter: WlanBssScanFilter { channel_mask, ..*filter },
            dwell_us: dwell_ms * 1000,
            ..Scan::EMPTY
        };
        self.set_mlme(MlmeState::ScanSetup);
        Ok(())
    }

    fn scan_next_channel(&mut self) {
        let mut mask = self.scan.filter.channel_mask;
        if mask == 0 {
            mask = self.callbacks.scan_end(self) & u32::from(self.calib.header().enabled_ch_mask);
            if mask == 0 {
                self.set_mlme(MlmeState::Idle);
                return;
            }
            self.scan.channel = NUM_CHANNELS;
        }
        let channel = next_channel(self.scan.channel, mask);
        self.set_channel(channel);

        let scan = &mut self.scan;
        scan.channel = channel;
        scan.filter.channel_mask = mask & !(1 << channel);
        scan.elapsed_us = 0;
        // Active scans send four requests on each channel.
        scan.update_period_us =
            if scan.is_active() { scan.dwell_us.div_ceil(4) } else { scan.dwell_us };
        self.set_mlme(MlmeState::ScanBusy);
    }

    fn continue_scan(&mut self) {
        if let Some(ssid) = self.scan.filter.ssid()
            && !ssid.is_empty()
            && let Some(packet) = self.new_probe_request(self.scan.filter.target_bssid, ssid)
        {
            self.send_mgmt(packet);
        }
        let scan = &mut self.scan;
        scan.elapsed_us += scan.update_period_us;
        let is_last = scan.elapsed_us >= scan.dwell_us;
        let target = if is_last { MlmeState::ScanSetup } else { MlmeState::ScanBusy };
        self.start_timer(Timer::Timeout, self.scan.update_period_us, target);
    }

    /// Waits for a beacon of the network.
    #[doc(alias = "mwlMlmeJoin")]
    pub fn join_bss(&mut self, bss: &WlanBssDesc, timeout_ms: u32) -> Result<(), Error> {
        const CAP_SHORT_PREAMBLE: u16 = 1 << 5;

        if timeout_ms < 100 {
            return Err(Error::InvalidArgument);
        }
        self.prepare_unjoined()?;

        self.set_channel(bss.channel.into());
        self.set_bssid(bss.bssid);
        self.set_ssid(bss.ssid());
        self.set_preamble(bss.ieee_caps & CAP_SHORT_PREAMBLE != 0);
        self.start_if_idle();
        self.start_timer(Timer::Timeout, timeout_ms * 1000, MlmeState::JoinDone);
        self.set_mlme(MlmeState::JoinBusy);
        Ok(())
    }

    /// The first beacon arrived.
    #[inline(never)]
    pub(super) fn join(&self, beacon: &WlanBeaconHdr, extra: &WlanBssExtra<'_>) {
        self.system.stop_timer(Timer::Timeout);
        let dtim_period = extra.tim.map_or(1, |(tim, _)| tim.dtim_period);
        self.write(W_LISTENINT, dtim_period.into());
        self.write(W_LISTENCOUNT, 0);
        self.write(W_BEACONINT, beacon.interval);
        self.write(W_POWER_TX, self.read(W_POWER_TX) | 1);
        self.system.with_irq_state(|s| {
            s.has_beacon_sync = true;
            s.beacon_loss_threshold = MAX_LOST_BEACONS;
        });
        self.set_mlme(MlmeState::JoinDone);
    }

    fn end_join(&mut self) {
        self.set_mlme(MlmeState::Idle);
        self.callbacks.join_end(self, self.has_beacon_sync());
    }

    fn check_timeout(&self, timeout_ms: u32, status: MwlStatus) -> Result<(), Error> {
        if timeout_ms < 100 {
            return Err(Error::InvalidArgument);
        }
        if self.mode < MwlMode::LocalGuest || self.status() != status {
            return Err(Error::WrongState);
        }
        Ok(())
    }

    /// Authenticates with the network that the device joined.
    #[doc(alias = "mwlMlmeAuthenticate")]
    pub fn authenticate(&mut self, timeout_ms: u32) -> Result<(), Error> {
        self.check_timeout(timeout_ms, MwlStatus::Class1)?;
        if !self.has_beacon_sync() {
            return Err(Error::WrongState);
        }
        self.prepare()?;

        // Open System or Shared Key.
        let algorithm_id = self.wep_enabled.into();
        let header = WlanAuthHdr { algorithm_id, sequence_num: 1, status: 0 };
        self.auth.reply = self.new_auth(&header, &[]);
        if self.auth.reply.is_none() {
            self.set_mlme(MlmeState::Idle);
            return Err(Error::OutOfMemory);
        }
        self.auth.status = STATUS_AUTH_TIMEOUT;
        self.start_timer(Timer::Timeout, timeout_ms * 1000, MlmeState::AuthDone);
        self.set_mlme(MlmeState::AuthBusy);
        Ok(())
    }

    pub(super) fn handle_auth(&mut self, packet: &mut S::Packet) {
        const SHARED_KEY: u16 = 1;

        let Some(mut header) = packet.pop_front::<WlanAuthHdr>() else {
            return;
        };
        if header.algorithm_id != self.wep_enabled.into() {
            return;
        }
        let is_shared_key = header.algorithm_id == SHARED_KEY;
        let is_done = if is_shared_key {
            header.status != 0 || header.sequence_num == 4
        } else {
            header.sequence_num == 2
        };
        if is_done {
            self.auth.status = header.status;
            self.set_mlme(MlmeState::AuthDone);
        } else if is_shared_key && header.sequence_num == 2 {
            let Some((id, challenge)) = InfoElements(packet.data()).next() else {
                return;
            };
            if id != WlanEid::ChallengeText as u8 || challenge.is_empty() {
                return;
            }
            self.system.stop_timer(Timer::Delay);
            self.auth.reply = None;
            header.sequence_num = 3;
            self.auth.reply = self.new_auth(&header, challenge);
            if self.auth.reply.is_some() {
                self.start_timer(Timer::Delay, AUTH_ANSWER_DELAY_US, MlmeState::AuthBusy);
            }
        }
    }

    fn end_auth(&mut self) {
        self.system.stop_timer(Timer::Timeout);
        self.system.stop_timer(Timer::Delay);
        self.auth.reply = None;
        self.set_mlme(MlmeState::Idle);
        if self.auth.status == 0 {
            self.set_status(MwlStatus::Class2);
        }
        self.callbacks.auth_end(self, self.auth.status);
    }

    /// Associates with the network after the authentication.
    ///
    /// Some access points refuse stations that do not support the CCK rates, which the hardware
    /// lacks. `fake_cck_rates` lies to them.
    #[doc(alias = "mwlMlmeAssociate")]
    pub fn associate(&mut self, timeout_ms: u32, fake_cck_rates: bool) -> Result<(), Error> {
        self.check_timeout(timeout_ms, MwlStatus::Class2)?;
        self.prepare()?;
        self.assoc = Assoc { status: STATUS_UNSPECIFIED, fake_cck_rates };
        self.start_timer(Timer::Timeout, timeout_ms * 1000, MlmeState::AssocDone);
        self.set_mlme(MlmeState::AssocBusy);
        Ok(())
    }

    pub(super) fn handle_assoc_response(&mut self, packet: &mut S::Packet) {
        if let Some(header) = packet.pop_front::<WlanAssocRespHdr>() {
            self.assoc.status = header.status;
            self.set_mlme(MlmeState::AssocDone);
        }
    }

    fn end_assoc(&mut self) {
        self.system.stop_timer(Timer::Timeout);
        self.set_mlme(MlmeState::Idle);
        // A failure also ends the authentication.
        let ok = self.assoc.status == 0;
        self.set_status(if ok { MwlStatus::Class3 } else { MwlStatus::Class1 });
        self.callbacks.assoc_end(self, self.assoc.status);
    }

    /// Leaves the network. [`Callbacks::state_lost`] reports the end.
    #[doc(alias = "mwlMlmeDeauthenticate")]
    pub fn deauthenticate(&mut self) -> Result<(), Error> {
        if self.mode < MwlMode::LocalGuest || self.status() != MwlStatus::Class3 {
            return Err(Error::WrongState);
        }
        self.prepare()?;
        match self.new_deauth(REASON_LEAVING) {
            Some(packet) => {
                self.send_deauth(packet);
                Ok(())
            }
            None => {
                self.set_mlme(MlmeState::Idle);
                Err(Error::OutOfMemory)
            }
        }
    }

    pub(super) fn deauth_sent(&mut self, event: MwlTxEvent) {
        if event != MwlTxEvent::Queued {
            self.lose_state(REASON_LEAVING, MwlStatus::Class1);
        }
    }

    pub(super) fn handle_state_loss(&mut self, packet: &mut S::Packet, new_status: MwlStatus) {
        if let Some(reason) = packet.pop_front() {
            self.lose_state(reason, new_status);
        }
    }

    #[inline(never)]
    pub(super) fn beacon_lost(&mut self) {
        self.lose_state(REASON_UNSPECIFIED, MwlStatus::Class1);
    }

    fn lose_state(&mut self, reason: u16, new_status: MwlStatus) {
        self.loss = Loss { reason, new_status };
        self.set_mlme(MlmeState::StateLost);
    }

    fn end_state_loss(&mut self) {
        let Loss { reason, new_status } = self.loss;
        self.set_status(new_status);
        self.set_mlme(MlmeState::Idle);
        self.auth.reply = None;
        self.clear_queues();
        if self.is_stopping {
            self.stop();
        } else {
            self.callbacks.state_lost(self, new_status, reason);
        }
    }

    #[inline(never)]
    pub(super) fn run_mlme(&mut self) {
        match self.system.with_irq_state(|s| s.mlme) {
            MlmeState::Idle | MlmeState::Preparing | MlmeState::JoinBusy => {}
            MlmeState::ScanSetup => self.scan_next_channel(),
            MlmeState::ScanBusy => self.continue_scan(),
            MlmeState::JoinDone => self.end_join(),
            MlmeState::AuthBusy => {
                if let Some(packet) = self.auth.reply.take() {
                    self.send_mgmt(packet);
                }
            }
            MlmeState::AuthDone => self.end_auth(),
            MlmeState::AssocBusy => {
                if let Some(packet) = self.new_assoc_request(self.assoc.fake_cck_rates) {
                    self.send_mgmt(packet);
                }
            }
            MlmeState::AssocDone => self.end_assoc(),
            MlmeState::StateLost => self.end_state_loss(),
        }
    }
}
