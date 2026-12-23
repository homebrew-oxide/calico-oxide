// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

crate::c_enum! {
    pub enum CdcPage {
        Control = 0,
        Sound = 1,
        TscControl = 3,
        /// 0x04..0x05
        AdcCoeffs = 4,
        /// 0x08..0x0b
        DacCoeffsA = 8,
        /// 0x0c..0x0f
        DacCoeffsB = 0xc,
        /// 0x20..0x2b
        AdcInstr = 0x20,
        /// 0x40..0x5f
        DacInstr = 0x40,
        Dummy = 0x63,
        TscData = 0xfc,
        /// Nintendo custom
        DsMode = 0xff,
    }
}

crate::c_enum! {
    pub enum CdcTscCtrlReg {
        SarAdcCtrl = 2,
        SarAdcConvMode = 3,
        PrechargeSense = 4,
        PanelVoltStblz = 5,
        Status0 = 9,
        /// Normally 0x0d. Not exactly following datasheet
        BufferMode = 0xe,
        ScanModeTimer = 0xf,
        DebounceTimer = 0x12,
        DacDataPath = 0x3f,
        AdcDigitalMic = 0x51,
        AdcDigitalVolFine = 0x52,
    }
}

crate::c_enum! {
    pub enum CdcTscSndReg {
        MicBias = 0x2e,
        MicPga = 0x2f,
    }
}
