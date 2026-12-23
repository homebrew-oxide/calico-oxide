// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

use crate::{scfg::is_present, thread::sleep_us};
use calico_abi::scfg::*;
use calico_hw::regs::REG_SCFG_MC;

pub fn set_card_power(on: bool) -> bool {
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
