// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

pub const PMIC_CTRL_SOUND_ENABLE: u32 = 1 << 0;

pub const PMIC_CTRL_SOUND_MUTE: u32 = 1 << 1;

pub const PMIC_CTRL_LCD_BL_BOTTOM: u32 = 1 << 2;

pub const PMIC_CTRL_LCD_BL_TOP: u32 = 1 << 3;

pub const PMIC_CTRL_LED_STEADY: u32 = 0 << 4;

pub const PMIC_CTRL_LED_BLINK_SLOW: u32 = 1 << 4;

pub const PMIC_CTRL_LED_BLINK_FAST: u32 = 3 << 4;

pub const PMIC_CTRL_LED_MASK: u32 = 3 << 4;

pub const PMIC_CTRL_SHUTDOWN: u32 = 1 << 6;

pub const PMIC_BATT_STAT_NORMAL: u32 = 0 << 0;

pub const PMIC_BATT_STAT_LOW: u32 = 1 << 0;

pub const PMIC_MIC_AMP_CTRL_ENABLE: u32 = 1 << 0;

#[doc(alias = "PMIC_MIC_AMP_GAIN")]
pub const fn pmic_mic_amp_gain(x: u32) -> u32 {
    x & 3
}

pub const PMIC_MIC_AMP_GAIN_MASK: u32 = 3 << 0;

#[doc(alias = "PMIC_BL_LEVEL")]
pub const fn pmic_bl_level(x: u32) -> u32 {
    x & 3
}

pub const PMIC_BL_LEVEL_MASK: u32 = 3 << 0;

pub const PMIC_BL_CHARGER_BL_MAX: u32 = 1 << 2;

pub const PMIC_BL_CHARGER_DETECTED: u32 = 1 << 3;

pub const PMIC_CTRL_EXT_RESET: u32 = 1 << 0;

pub const PMIC_CTRL_EXT_USER: u32 = 1 << 1;

crate::c_enum! {
    pub enum PmicRegister {
        Control = 0,
        BatteryStatus = 1,
        MicAmpControl = 2,
        MicAmpGain = 3,
        /// DS Lite exclusive
        BacklightLevel = 4,
        /// DSi exclusive
        ControlExt = 0x10,
    }
}

crate::c_enum! {
    pub enum PmicMicGain {
        P20 = 0,
        P40 = 1,
        P80 = 2,
        P160 = 3,
    }
}

/// Setting of the DS that is closest to a gain in steps of 0.5 dB.
#[doc(alias = "_pmMicGainToPmic")]
pub const fn pmic_mic_gain(gain: u32) -> PmicMicGain {
    use crate::pm::*;
    if gain < (PM_MIC_GAIN_20 + PM_MIC_GAIN_40) / 2 {
        PmicMicGain::P20
    } else if gain < (PM_MIC_GAIN_40 + PM_MIC_GAIN_80) / 2 {
        PmicMicGain::P40
    } else if gain < (PM_MIC_GAIN_80 + PM_MIC_GAIN_160) / 2 {
        PmicMicGain::P80
    } else {
        PmicMicGain::P160
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mic_gain_rounds_to_the_nearest_preset() {
        let gains = [0, 36, 37, 48, 49, 60, 61, 119].map(|g| pmic_mic_gain(g) as u32);
        assert_eq!(gains, [0, 0, 1, 1, 2, 2, 3, 3]);
    }
}
