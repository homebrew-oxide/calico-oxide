// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! General purpose pins.

use crate::dsi_only::gpio as imp;

pub use calico_abi::gpio::*;

dsi_gates! {
    /// Connects one of the two wireless modules of the DSi. Does nothing in DS mode.
    #[doc(alias = "gpioSetWlModule")]
    pub fn select_wireless(module: GpioWlModule) {
        imp::select_wireless(module)
    } else {}
}
