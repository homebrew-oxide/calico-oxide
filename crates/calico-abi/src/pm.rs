// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

crate::c_enum! {
    pub enum PmEvent {
        /// The console is about to enter sleep mode
        OnSleep = 0,
        /// The console is exiting sleep mode
        OnWakeup = 1,
        /// The application is exiting
        OnReset = 2,
    }
}

crate::c_enum! {
    pub enum PmLedMode {
        /// Steady LED (not blinking)
        Steady = 0,
        /// Slow blink (sleep mode)
        BlinkSlow = 1,
        /// Fast blink (wireless communications)
        BlinkFast = 3,
    }
}

pub const PM_BATT_CHARGING: u32 = 1 << 7;

#[doc(alias = "PM_BATT_LEVEL")]
pub const fn pm_batt_level(x: u32) -> u32 {
    x & 0x7f
}

/// Values that only apply to the ARM7.
/// Microphone gain that is about 20 on every console.
#[doc(alias = "PmMicGain_20")]
pub const PM_MIC_GAIN_20: u32 = 31;

#[doc(alias = "PmMicGain_40")]
pub const PM_MIC_GAIN_40: u32 = 43;

#[doc(alias = "PmMicGain_80")]
pub const PM_MIC_GAIN_80: u32 = 55;

#[doc(alias = "PmMicGain_160")]
pub const PM_MIC_GAIN_160: u32 = 67;

#[doc(alias = "PmMicGain_Max")]
pub const PM_MIC_GAIN_MAX: u32 = 119;

pub mod arm7 {
    #[allow(unused_imports)]
    use super::*;

    pub const POWCNT_SOUND: u32 = 1 << 0;

    pub const POWCNT_WL_MITSUMI: u32 = 1 << 1;

    pub const POWCNT_ALL: u32 = POWCNT_SOUND | POWCNT_WL_MITSUMI;
}

/// Values that only apply to the ARM9.
pub mod arm9 {
    #[allow(unused_imports)]
    use super::*;

    /// supposedly "do not write 0"
    pub const POWCNT_LCD: u32 = 1 << 0;

    pub const POWCNT_2D_GFX_A: u32 = 1 << 1;

    pub const POWCNT_3D_RENDER: u32 = 1 << 2;

    pub const POWCNT_3D_GEOMETRY: u32 = 1 << 3;

    pub const POWCNT_2D_GFX_B: u32 = 1 << 9;

    pub const POWCNT_ALL: u32 =
        POWCNT_2D_GFX_A | POWCNT_3D_RENDER | POWCNT_3D_GEOMETRY | POWCNT_2D_GFX_B;

    pub const POWCNT_LCD_SWAP: u32 = 1 << 15;

    crate::c_enum! {
        pub enum PmLcdLayout {
            /// 2D Engine A displays on the bottom screen, B on the bottom screen.
            BottomIsA = 0,
            /// 2D Engine B displays on the bottom screen, A on the top screen.
            BottomIsB = 1,
        }
    }
    #[allow(non_upper_case_globals)]
    impl PmLcdLayout {
        pub const TopIsB: Self = Self::BottomIsA;
        pub const TopIsA: Self = Self::BottomIsB;
    }
}
