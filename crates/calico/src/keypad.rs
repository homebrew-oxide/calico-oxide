// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Buttons.
//!
//! X, Y and the hinge are connected to the ARM7. The ARM9 only sees them while the ARM7 runs
//! `keypad::start_ext_server`.

use calico_hw::regs::REG_KEYINPUT;

pub use calico_abi::keypad::*;

/// The buttons that every processor sees: all but X, Y and the hinge.
#[doc(alias = "keypadGetInState")]
pub fn main_keys() -> u16 {
    !REG_KEYINPUT.read() & KEY_MASK as u16
}

/// Buttons that are held right now, as `KEY_*` bits.
#[doc(alias = "keypadGetState")]
pub fn state() -> u16 {
    #[cfg(calico_gba)]
    return main_keys();
    #[cfg(not(calico_gba))]
    return main_keys() | ext_state();
}

/// Reads the buttons into `keypad`.
#[doc(alias = "keypadRead")]
pub fn read(keypad: &mut Keypad) {
    keypad.update(state());
}

#[cfg(target_feature = "v5te")]
fn ext_state() -> u16 {
    use calico_hw::{mem::TRANSFER, shared_field};
    shared_field!(TRANSFER, keypad_ext).read()
}

#[cfg(not(any(target_feature = "v5te", calico_gba)))]
pub use arm7::*;
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
mod arm7 {
    use super::*;
    use crate::{
        sync::Mutex,
        tick::{TickTask, TooManyTasks, ticks_from_usec},
    };
    use calico_abi::gpio::*;
    use calico_hw::{bios, mem::TRANSFER, regs::REG_RCNT_EXT, shared_field};

    static SERVER: Mutex<Option<TickTask>> = Mutex::new(None);

    /// State of X, Y, the debug button and the hinge.
    #[doc(alias = "keypadGetExtState")]
    pub fn ext_state() -> u16 {
        let pins = u32::from(REG_RCNT_EXT.read());
        let keys = (!pins & (RCNT_EXT_X | RCNT_EXT_Y | RCNT_EXT_DEBUG)) * KEY_X;
        let hinge = if pins & RCNT_EXT_HINGE != 0 { KEY_HINGE } else { 0 };
        (keys | hinge) as u16
    }

    /// Publishes [`ext_state`] for the ARM9 every 4 ms.
    #[doc(alias = "keypadStartExtServer")]
    pub fn start_ext_server() -> Result<(), TooManyTasks> {
        // The pins read as 0 for a moment after power-on.
        while REG_RCNT_EXT.read() == 0 {
            bios::wait_by_loop(0x1000);
        }
        let publish = &|| shared_field!(TRANSFER, keypad_ext).write(ext_state());
        *SERVER.lock() = Some(TickTask::start(publish, 0, ticks_from_usec(4000))?);
        Ok(())
    }
}
