// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! DMA channels that the DSi adds.
//!
//! A transfer moves blocks (the unit that is not interrupted), in groups of a transfer size, until
//! a total size is reached. All sizes are in words.

use crate::regs::Reg;
use calico_abi::{io::*, ndma::*};

#[cfg(not(target_feature = "v5te"))]
pub use calico_abi::ndma::arm7::NdmaTiming;
#[cfg(target_feature = "v5te")]
pub use calico_abi::ndma::arm9::NdmaTiming;
pub use calico_abi::ndma::{NdmaMode, NdmaTxMode};

macro_rules! channel_regs {
    ($($(#[$meta:meta])* $name:ident = $offset:ident;)*) => {
        $(
            $(#[$meta])*
            ///
            /// # Safety
            ///
            /// Changing the registers of a channel makes the hardware write to memory. The transfer
            /// has to stay inside memory that belongs to the caller until it ends.
            pub const unsafe fn $name(ch: usize) -> Reg<u32> {
                assert!(ch < 4);
                // SAFETY: the register exists. The caller takes care of the transfer.
                unsafe { Reg::at($offset(ch as u32)) }
            }
        )*
    };
}

channel_regs! {
    /// Source address.
    #[doc(alias = "REG_NDMAxSAD")]
    source = io_ndmaxsad;
    /// Destination address.
    #[doc(alias = "REG_NDMAxDAD")]
    dest = io_ndmaxdad;
    /// Total size, for [`NdmaTxMode::Timing`].
    #[doc(alias = "REG_NDMAxTCNT")]
    total_count = io_ndmaxtcnt;
    /// Size of each transfer.
    #[doc(alias = "REG_NDMAxWCNT")]
    word_count = io_ndmaxwcnt;
    /// Pause between blocks, see [`ndma_calc_block_timer`].
    #[doc(alias = "REG_NDMAxBCNT")]
    block_timer = io_ndmaxbcnt;
    /// Value for [`NdmaMode::FillData`].
    #[doc(alias = "REG_NDMAxFDATA")]
    fill_data = io_ndmaxfdata;
    /// Control register.
    #[doc(alias = "REG_NDMAxCNT")]
    control = io_ndmaxcnt;
}

/// Arbitration between the channels.
// SAFETY: the register only sets priorities.
pub const REG_NDMAGCNT: Reg<u32> = unsafe { Reg::at(IO_NDMAGCNT) };

#[doc(alias = "ndmaIsBusy")]
pub fn is_busy(ch: usize) -> bool {
    // SAFETY: only reads the register.
    unsafe { control(ch) }.read() & NDMA_START != 0
}

#[doc(alias = "ndmaBusyWait")]
pub fn busy_wait(ch: usize) {
    while is_busy(ch) {}
}

const fn immediate(src: NdmaMode) -> u32 {
    ndma_dst_mode(NdmaMode::Increment as u32)
        | ndma_src_mode(src as u32)
        | ndma_blk_words(1)
        | ndma_tx_mode(NdmaTxMode::Immediate as u32)
        | NDMA_START
}

/// Starts copying `count` words.
///
/// # Safety
///
/// Both pointers have to be valid for the transfer until it ends.
#[doc(alias = "ndmaStartCopy32")]
pub unsafe fn start_copy32(ch: usize, dst: *mut u32, src: *const u32, count: usize) {
    // SAFETY: the caller upholds the requirements.
    unsafe {
        source(ch).write(src as usize as u32);
        dest(ch).write(dst as usize as u32);
        block_timer(ch).write(0);
        word_count(ch).write(count as u32);
        control(ch).write(immediate(NdmaMode::Increment));
    }
}

/// Starts filling `count` words.
///
/// # Safety
///
/// `dst` has to be valid for the transfer until it ends.
#[doc(alias = "ndmaStartFill32")]
pub unsafe fn start_fill32(ch: usize, dst: *mut u32, value: u32, count: usize) {
    // SAFETY: the caller upholds the requirements.
    unsafe {
        fill_data(ch).write(value);
        dest(ch).write(dst as usize as u32);
        block_timer(ch).write(0);
        word_count(ch).write(count as u32);
        control(ch).write(immediate(NdmaMode::FillData));
    }
}
