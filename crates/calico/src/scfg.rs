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

/// Switches the power of the DS cartridge slot. Returns `false` where that is not possible.
///
/// After switching it on, the owner of the slot still has to end the reset of the card.
#[cfg(not(target_feature = "v5te"))]
#[doc(alias = "scfgSetMcPower")]
pub fn set_card_power(on: bool) -> bool {
    use crate::thread::sleep_us;
    use calico_hw::regs::REG_SCFG_MC;

    if !is_present() {
        return false;
    }
    let state = || u32::from(REG_SCFG_MC.read()) & SCFG_MC_POWER_MASK;
    let set = |state| REG_SCFG_MC.modify(|v| v & !(SCFG_MC_POWER_MASK as u16) | state as u16);
    while state() == SCFG_MC_POWER_OFF_REQ {
        sleep_us(1000);
    }
    if on && state() == SCFG_MC_POWER_OFF {
        sleep_us(1000);
        set(SCFG_MC_POWER_ON_REQ);
        sleep_us(10_000);
        set(SCFG_MC_POWER_ON);
        // The card needs this long before its reset may end.
        sleep_us(27_000);
    } else if !on && state() == SCFG_MC_POWER_ON {
        set(SCFG_MC_POWER_OFF_REQ);
        while state() != SCFG_MC_POWER_OFF {
            sleep_us(1000);
        }
    }
    true
}
