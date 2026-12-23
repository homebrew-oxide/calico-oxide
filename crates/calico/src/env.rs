// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Information that the firmware and the loader left in main RAM.

pub use calico_abi::env::*;
pub use calico_hw::mem::{
    APP_NDS_HEADER, APP_TWL_HEADER, ARGV_HEADER, BOOT_PARAM, BOOTSTUB, CARD_NDS_HEADER,
    CARD_TWL_HEADER, EXTRA_INFO, FW_BOOT_INFO, SCFG_BACKUP, Shared, TWL_DEVICE_LIST,
    TWL_NORMAL_INFO, TWL_RESET_FLAGS, TWL_SECURE_INFO, TWL_WL_FIRM_INFO, USER_SETTINGS,
};

#[cfg(not(target_feature = "v5te"))]
pub use arm7::read_nvram_settings;

#[cfg(not(target_feature = "v5te"))]
mod arm7 {
    use super::*;
    use crate::{nvram, spi};
    use calico_hw::shared_field;

    fn settings_address(bus: &mut spi::SpiBus) -> u32 {
        let offset = shared_field!(EXTRA_INFO, nvram_offset_div8);
        if offset.read() == 0 {
            let mut raw = [0; 2];
            nvram::read(bus, &mut raw, 0x20);
            offset.write(u16::from_le_bytes(raw));

            let mut console = [0];
            nvram::read(bus, &mut console, 0x1d);
            let console = if console[0] == 0xff { EnvConsoleType::DS as u8 } else { console[0] };
            shared_field!(EXTRA_INFO, nvram_console_type).write(console);
        }
        u32::from(offset.read()) * 8
    }

    /// Loads [`USER_SETTINGS`] and the console type. The settings are all 0 if none are valid.
    #[doc(alias = "envReadNvramSettings")]
    #[cold]
    #[inline(never)]
    pub fn read_nvram_settings() {
        let mut bus = spi::lock();
        nvram::wait_ready(&mut bus);
        let address = settings_address(&mut bus);
        let mut slots = [[0; USER_SETTINGS_SLOT_SZ]; 2];
        nvram::read(&mut bus, slots.as_flattened_mut(), address);
        let settings = choose_user_settings(&slots).unwrap_or([0; _]);
        USER_SETTINGS.write_bytes(&settings);
    }
}
