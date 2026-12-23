// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

crate::c_enum! {
    pub enum TscPowerMode {
        Auto = 0,
        AdcOn = 1,
        RefOn = 2,
        AllOn = 3,
    }
}

crate::c_enum! {
    pub enum TscRef {
        Differential = 0,
        SingleEnded = 4,
    }
}

crate::c_enum! {
    pub enum TscConvMode {
        Bits12 = 0,
        Bits8 = 8,
    }
}

crate::c_enum! {
    pub enum TscChannel {
        T0 = 4,
        Y = 0x10,
        VBAT = 0x24,
        Z1 = 0x30,
        Z2 = 0x40,
        X = 0x50,
        AUX = 0x64,
        T1 = 0x74,
    }
}

crate::c_enum! {
    pub enum TscResult {
        None = 0,
        Noisy = 1,
        Valid = 2,
    }
}
