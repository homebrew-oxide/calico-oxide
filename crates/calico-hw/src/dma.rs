// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! DMA channels.
//!
//! DMA cannot reach the tightly coupled memory of the ARM9 and does not see its data cache.

use crate::regs::Reg;
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
use calico_abi::dma::arm7::*;
#[cfg(target_feature = "v5te")]
use calico_abi::dma::arm9::*;
#[cfg(not(calico_gba))]
use calico_abi::dma::*;
#[cfg(calico_gba)]
use calico_abi::gba::dma::*;
use calico_abi::io::*;

pub use calico_abi::dma::DmaMode;
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
pub use calico_abi::dma::arm7::DmaTiming;
#[cfg(target_feature = "v5te")]
pub use calico_abi::dma::arm9::DmaTiming;
#[cfg(calico_gba)]
pub use calico_abi::gba::dma::DmaTiming;

/// Source address register.
///
/// # Safety
///
/// Changing the registers of a channel makes the hardware write to memory. The transfer has to stay
/// inside memory that belongs to the caller until it ends.
#[doc(alias = "REG_DMAxSAD")]
pub const unsafe fn source(ch: usize) -> Reg<u32> {
    assert!(ch < 4);
    // SAFETY: the register exists. The caller takes care of the transfer.
    unsafe { Reg::at(io_dmaxsad(ch as u32)) }
}

/// Destination address register.
///
/// # Safety
///
/// As for [`source`].
#[doc(alias = "REG_DMAxDAD")]
pub const unsafe fn dest(ch: usize) -> Reg<u32> {
    assert!(ch < 4);
    // SAFETY: as for `source`.
    unsafe { Reg::at(io_dmaxdad(ch as u32)) }
}

/// Word count and control register.
///
/// # Safety
///
/// As for [`source`].
#[doc(alias("REG_DMAxCNT", "REG_DMAxCNT_L"))]
pub const unsafe fn control(ch: usize) -> Reg<u32> {
    assert!(ch < 4);
    // SAFETY: as for `source`.
    unsafe { Reg::at(io_dmaxcnt(ch as u32)) }
}

/// Upper half of [`control`], with the flags.
///
/// # Safety
///
/// As for [`source`].
#[doc(alias = "REG_DMAxCNT_H")]
pub const unsafe fn control_flags(ch: usize) -> Reg<u16> {
    assert!(ch < 4);
    // SAFETY: as for `source`.
    unsafe { Reg::at(io_dmaxcnt(ch as u32) + 2) }
}

/// Word that holds the value of a fill. The ARM9 has registers for this.
#[doc(alias("REG_DMAxFIL", "__dma_fill"))]
pub fn fill_value(ch: usize) -> *mut u32 {
    assert!(ch < 4);
    #[cfg(target_feature = "v5te")]
    return (calico_abi::mm::MM_IO + calico_abi::io::arm9::io_dmaxfil(ch as u32)) as usize
        as *mut u32;
    #[cfg(not(target_feature = "v5te"))]
    {
        unsafe extern "C" {
            static mut __dma_fill: [u32; 4];
        }
        (&raw mut __dma_fill).cast::<u32>().wrapping_add(ch)
    }
}

#[doc(alias = "dmaIsBusy")]
pub fn is_busy(ch: usize) -> bool {
    // SAFETY: only reads the register.
    unsafe { control_flags(ch) }.read() & DMA_START as u16 != 0
}

#[doc(alias = "dmaBusyWait")]
pub fn busy_wait(ch: usize) {
    while is_busy(ch) {}
}

/// Programs a transfer of `count` units. `flags` go to the upper half of the control register.
///
/// # Safety
///
/// Both addresses have to be aligned and valid for the transfer until it ends.
#[doc(alias = "_dmaSetDmaCnt")]
pub unsafe fn start(ch: usize, dst: u32, src: u32, count: usize, flags: u32) {
    // SAFETY: the caller upholds the requirements.
    unsafe {
        source(ch).write(src);
        dest(ch).write(dst);
        control(ch).write((flags << 16) & !DMA_WCOUNT_MASK | count as u32 & DMA_WCOUNT_MASK);
    }
}

/// Bits of the control register that select what starts a transfer.
pub const fn timing(timing: DmaTiming) -> u32 {
    dma_timing(timing as u32)
}

const fn immediate(src: DmaMode, unit: u32) -> u32 {
    dma_mode_dst(DmaMode::Increment as u32)
        | dma_mode_src(src as u32)
        | unit
        | dma_timing(DmaTiming::Immediate as u32)
        | DMA_START
}

macro_rules! transfers {
    ($($(#[$copy_meta:meta])* $copy:ident, $(#[$fill_meta:meta])* $fill:ident: $ty:ty = $unit:expr;)*) => {
        $(
            /// Starts copying `count` units.
            ///
            /// # Safety
            ///
            /// As for [`start`].
            $(#[$copy_meta])*
            pub unsafe fn $copy(ch: usize, dst: *mut $ty, src: *const $ty, count: usize) {
                let flags = immediate(DmaMode::Increment, $unit);
                // SAFETY: the caller upholds the requirements.
                unsafe { start(ch, dst as usize as u32, src as usize as u32, count, flags) }
            }

            /// Starts filling `count` units.
            ///
            /// # Safety
            ///
            /// As for [`start`].
            $(#[$fill_meta])*
            pub unsafe fn $fill(ch: usize, dst: *mut $ty, value: $ty, count: usize) {
                let fill = fill_value(ch);
                let flags = immediate(DmaMode::Fixed, $unit);
                // SAFETY: the word is reserved for the fills of this channel. The caller upholds
                // the other requirements.
                unsafe {
                    fill.write_volatile(value.into());
                    start(ch, dst as usize as u32, fill as usize as u32, count, flags);
                }
            }
        )*
    };
}

transfers! {
    #[doc(alias = "dmaStartCopy32")]
    start_copy32,
    #[doc(alias = "dmaStartFill32")]
    start_fill32: u32 = DMA_UNIT_32;
    #[doc(alias = "dmaStartCopy16")]
    start_copy16,
    #[doc(alias = "dmaStartFill16")]
    start_fill16: u16 = DMA_UNIT_16;
}
