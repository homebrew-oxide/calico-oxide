// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Setup of the hardware. It does not have to be fast, so the linker script `ds7.ld` keeps it in main
//! RAM, together with the modules for calibration data and management frames.

use super::{calib::rf3_command, *};
use crate::wlan::{WlanAuthData, WlanBssAuthType};

impl<S: System> Device<S> {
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
}
