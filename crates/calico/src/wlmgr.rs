// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Wireless networks for the ARM9.
//!
//! The ARM7 drives the wireless hardware: that of the DS, or the better one of the DSi if the
//! program runs in DSi mode. This module hides the differences. The ARM7 has to call
//! `start_server`.

pub use calico_abi::wlmgr::{WlMgrEvent, WlMgrMode, WlMgrState};
pub use calico_dev::wlan::{WlanAuthData, WlanBssAuthType, WlanBssDesc, WlanBssScanFilter};

#[cfg(not(target_feature = "v5te"))]
mod arm7;
#[cfg(target_feature = "v5te")]
mod arm9;

#[cfg(not(target_feature = "v5te"))]
pub use arm7::*;
#[cfg(target_feature = "v5te")]
pub use arm9::*;
