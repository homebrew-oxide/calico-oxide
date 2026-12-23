// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Entry point of programs.

/// Defines the function that runs after startup.
///
/// Returning from it ends the program like `pm::exit` with code 0, and on the GBA starts it again.
#[macro_export]
macro_rules! entry {
    ($main:path) => {
        #[allow(unsafe_code)]
        #[unsafe(no_mangle)]
        extern "C" fn __calico_main() -> ! {
            let main: fn() = $main;
            main();
            $crate::start::finish()
        }
    };
}

/// Sets the stack size of the main thread. Stacks that do not fit into DTCM are placed in main
/// RAM.
#[cfg(target_feature = "v5te")]
#[macro_export]
macro_rules! main_stack_size {
    ($size:expr) => {
        #[allow(unsafe_code)]
        #[unsafe(no_mangle)]
        static __stacksize__: u32 = $size;
    };
}

/// What [`entry!`](crate::entry) does after `main`.
#[doc(hidden)]
pub fn finish() -> ! {
    #[cfg(calico_gba)]
    calico_hw::bios::soft_reset();
    #[cfg(not(calico_gba))]
    crate::pm::exit(0)
}

#[cfg(not(calico_gba))]
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn __calico_init() {
    crate::pxi::init();
    #[cfg(target_feature = "v5te")]
    {
        crate::system::reset_video();
        crate::pm::init();
    }
    #[cfg(not(target_feature = "v5te"))]
    {
        let flags = calico_hw::shared_field!(crate::env::APP_TWL_HEADER, twl_flags2);
        crate::codec::set_dsi_mode(crate::system::is_dsi_mode() && flags.read() & 1 != 0);
        crate::blk::shelter_dldi();
    }
}
