// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Launch requests for the system menu of the DSi, which it reads when the console restarts.
//!
//! After setting one, call [`pm::clear_jump_target`](crate::pm::clear_jump_target) and end the
//! program.

use crate::system::is_dsi_mode;
use calico_abi::mm_env::{MM_ENV_TWL_AUTOLOAD, MM_ENV_TWL_AUTOLOAD_PARAM};
use calico_hw::{
    mem::{APP_TWL_HEADER, Shared, TWL_RESET_FLAGS},
    shared_field,
};

pub use calico_abi::tlnc::*;

// SAFETY: the memory map reserves these addresses for the structures, which only have integer
// fields.
#[allow(unsafe_code)]
const AREA: Shared<TlncArea> = unsafe { Shared::at(MM_ENV_TWL_AUTOLOAD) };
// SAFETY: as above.
#[allow(unsafe_code)]
const PARAM_AREA: Shared<TlncParamArea> = unsafe { Shared::at(MM_ENV_TWL_AUTOLOAD_PARAM) };

/// Unlike most shared memory, the ARM9 accesses these areas through its cache.
#[cfg(target_feature = "v5te")]
fn flush<T: Copy>(area: Shared<T>) {
    calico_hw::cache::dcache_flush(area.as_ptr(), size_of::<T>());
}

#[cfg(not(target_feature = "v5te"))]
fn flush<T>(_: Shared<T>) {}

/// The request that started this program. Always `None` in DS mode.
#[doc(alias("tlncGetData", "tlncGetDataTWL"))]
pub fn data() -> Option<TlncData> {
    if !is_dsi_mode() {
        return None;
    }
    let flags = TWL_RESET_FLAGS.read();
    if !flags.is_valid() || !flags.is_warmboot() || flags.skip_tlnc() {
        return None;
    }
    // Written back and dropped from the cache, because nothing changed it here.
    flush(AREA);
    AREA.read().check()
}

/// Sets the next request. Does nothing in DS mode.
#[doc(alias("tlncSetData", "tlncSetDataTWL"))]
pub fn set_data(data: TlncData) {
    if is_dsi_mode() {
        AREA.write(TlncArea::new(data));
        flush(AREA);
    }
}

/// The parameters that this program got. Always `None` in DS mode.
#[doc(alias("tlncGetParam", "tlncGetParamTWL"))]
pub fn param() -> Option<TlncParam> {
    if !is_dsi_mode() {
        return None;
    }
    TlncParam::from_area(&PARAM_AREA.read())
}

/// Sets the parameters for the next program. Does nothing in DS mode.
#[doc(alias("tlncSetParam", "tlncSetParamTWL"))]
pub fn set_param(param: &TlncParam) {
    if is_dsi_mode() {
        PARAM_AREA.write(*param.area());
        flush(PARAM_AREA);
    }
}

/// Requests a homebrew program. The first argument is its full path, starting with `sd:/`.
///
/// This needs a homebrew loader that supports it. Returns `false` in DS mode, without arguments
/// and when they take more than [`TLNC_MAX_PARAM_SZ`] bytes.
#[doc(alias("tlncSetJumpByArgv", "tlncSetJumpByArgvTWL"))]
pub fn set_jump_by_argv(args: &[&[u8]]) -> bool {
    if !is_dsi_mode() {
        return false;
    }
    let mut buffer = [0; TLNC_MAX_PARAM_SZ as usize];
    let mut len = 0;
    for arg in args {
        let Some(space) = buffer.get_mut(len..).filter(|space| space.len() > arg.len()) else {
            return false;
        };
        space[..arg.len()].copy_from_slice(arg);
        len += arg.len() + 1;
    }
    let title_id = u64::from(shared_field!(APP_TWL_HEADER, title_id_low).read())
        | u64::from(shared_field!(APP_TWL_HEADER, title_id_high).read()) << 32;
    let makercode = u16::from_le_bytes(shared_field!(APP_TWL_HEADER, base.makercode).read());
    let Ok(param) = TlncParam::new(title_id, makercode, 0, &buffer[..len], &[]) else {
        return false;
    };
    if len == 0 {
        return false;
    }
    set_param(&param);
    set_data(TlncData::new(title_id, 1, TlncAppType::Ram).with_skip_intro());
    true
}
