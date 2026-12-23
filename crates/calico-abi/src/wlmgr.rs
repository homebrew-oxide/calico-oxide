// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

crate::c_enum! {
    pub enum WlMgrMode {
        /// Infrastructure mode (i.e. normal Wi-Fi access)
        Infrastructure = 0,
        /// Local wireless communications (not yet supported)
        LocalComms = 1,
    }
}

crate::c_enum! {
    pub enum WlMgrState {
        /// Wireless interface is stopped
        Stopped = 0,
        /// Wireless interface is being started
        Starting = 1,
        /// Wireless interface is started and idle
        Idle = 2,
        /// Wireless interface is scanning for networks
        Scanning = 3,
        /// Wireless interface is associating to a network
        Associating = 4,
        /// Wireless interface is associated to a network
        Associated = 5,
        /// Wireless interface is disassociating from a network
        Disassociating = 6,
    }
}
#[allow(non_upper_case_globals)]
impl WlMgrState {
    /// Wireless interface is being stopped
    pub const Stopping: Self = Self::Starting;
}

crate::c_enum! {
    pub enum WlMgrEvent {
        /// The wireless interface entered a new state (see `WlMgrState`)
        NewState = 0,
        /// The last wireless manager command failed
        CmdFailed = 1,
        /// Network scanning completed
        ScanComplete = 2,
        /// The wireless interface was disconnected from the network
        Disconnected = 3,
    }
}

/// Values that only apply to the ARM9.
pub mod arm9 {
    #[allow(unused_imports)]
    use super::*;

    pub const WLMGR_DEFAULT_THREAD_PRIO: u32 = 0x10;
}
