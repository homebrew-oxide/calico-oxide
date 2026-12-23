// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Microcontroller of the DSi, which watches the buttons and the battery.

use crate::{dsi_only::mcu as imp, i2c::NoAnswer, pmic, thread::SpawnError};

pub use calico_abi::mcu::*;

/// Receives the `MCU_IRQ_*` bit of an event, in a thread.
#[doc(alias = "McuIrqHandler")]
pub type Handler = fn(u32);

dsi_gates! {
    pub fn read(reg: McuRegister) -> Result<u8, NoAnswer> {
        imp::read(reg)
    } else { Err(NoAnswer) }

    pub fn write(reg: McuRegister, data: u8) -> Result<(), NoAnswer> {
        imp::write(reg, data)
    } else { Err(NoAnswer) }

    /// Sets the bus up for the firmware version of the controller. Does nothing in DS mode.
    #[doc(alias = "mcuInit")]
    pub fn init() {
        imp::init()
    } else {}

    /// Starts the thread that calls the handlers.
    ///
    /// # Panics
    ///
    /// Panics in DS mode.
    #[doc(alias = "mcuStartThread")]
    pub fn start(prio: u8) -> Result<(), SpawnError> {
        imp::start(prio)
    } else { panic!("only the DSi has this controller") }

    /// Sets the handler of the events in `mask`. Does nothing in DS mode.
    #[doc(alias = "mcuIrqSet")]
    pub fn set_handler(mask: u32, handler: Option<Handler>) {
        imp::set_handler(mask, handler)
    } else {}

    #[doc(alias("mcuGetPwrBtnState", "g_mcuPwrBtnState"))]
    pub fn power_button() -> McuPwrBtnState {
        imp::power_button()
    } else { McuPwrBtnState::Normal }

    /// Restarts the console.
    ///
    /// # Panics
    ///
    /// Panics in DS mode.
    #[doc(alias = "mcuIssueReset")]
    pub fn reset() -> ! {
        imp::reset()
    } else { panic!("only the DSi can restart") }

    /// Turns the console off.
    #[doc(alias = "mcuIssueShutdown")]
    pub fn shut_down() -> ! {
        imp::shut_down()
    } else { pmic::shut_down() }
}
