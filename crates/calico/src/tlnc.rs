// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Launch requests for the system menu of the DSi, which it reads when the console restarts.
//!
//! After setting one, call [`pm::clear_jump_target`](crate::pm::clear_jump_target) and end the
//! program.

use crate::dsi_only::tlnc as imp;

pub use calico_abi::tlnc::*;

dsi_gates! {
    /// The request that started this program. Always `None` in DS mode.
    #[doc(alias("tlncGetData", "tlncGetDataTWL"))]
    pub fn data() -> Option<TlncData> {
        imp::data()
    } else { None }

    /// Sets the next request. Does nothing in DS mode.
    #[doc(alias("tlncSetData", "tlncSetDataTWL"))]
    pub fn set_data(data: TlncData) {
        imp::set_data(data)
    } else {}

    /// The parameters that this program got. Always `None` in DS mode.
    #[doc(alias("tlncGetParam", "tlncGetParamTWL"))]
    pub fn param() -> Option<TlncParam> {
        imp::param()
    } else { None }

    /// Sets the parameters for the next program. Does nothing in DS mode.
    #[doc(alias("tlncSetParam", "tlncSetParamTWL"))]
    pub fn set_param(param: &TlncParam) {
        imp::set_param(param)
    } else {}

    /// Requests a homebrew program. The first argument is its full path, starting with `sd:/`.
    ///
    /// This needs a homebrew loader that supports it. Returns `false` in DS mode, without arguments
    /// and when they take more than [`TLNC_MAX_PARAM_SZ`] bytes.
    #[doc(alias("tlncSetJumpByArgv", "tlncSetJumpByArgvTWL"))]
    pub fn set_jump_by_argv(args: &[&[u8]]) -> bool {
        imp::set_jump_by_argv(args)
    } else { false }
}
