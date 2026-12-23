// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! System configuration of the DSi: clocks, cartridge power and memory mapping.

use calico_hw::regs::scfg_ext;

pub use calico_abi::scfg::*;
pub use calico_hw::regs::mbk;

/// Whether the configuration registers exist and the program may use them.
#[allow(unsafe_code)]
#[doc(alias = "scfgIsPresent")]
pub fn is_present() -> bool {
    // SAFETY: this only reads the register.
    let ext = unsafe { scfg_ext() }.read();
    ext & SCFG_EXT_HAS_SCFG != 0
}

/// Switches the power of the DS cartridge slot. Returns `false` where that is not possible.
///
/// After switching it on, the owner of the slot still has to end the reset of the card.
#[cfg(target_feature = "v5te")]
#[doc(alias = "scfgSetMcPower")]
pub fn set_card_power(on: bool) -> bool {
    use crate::pxi;
    use calico_abi::packet::{PmMsg, PmMsgType};
    let msg = PmMsg::new(PmMsgType::SetMcPower, on.into());
    pxi::send_and_receive(pxi::Channel::Power, msg.0) != 0
}

#[cfg(not(target_feature = "v5te"))]
dsi_gates! {
    /// Switches the power of the DS cartridge slot. Returns `false` where that is not possible.
    ///
    /// After switching it on, the owner of the slot still has to end the reset of the card.
    #[doc(alias = "scfgSetMcPower")]
    pub fn set_card_power(on: bool) -> bool {
        crate::dsi_only::scfg::set_card_power(on)
    } else { false }
}
