// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! System control processor and memory protection unit of the ARM9.

use calico_abi::cp15::CP15_PU_ENABLE;
use core::arch::asm;

macro_rules! cp15 {
    ($($(#[$get_meta:meta])* $get:ident, $(#[$set_meta:meta])* $set:ident = $reg:literal;)*) => {
        $(
            $(#[$get_meta])*
            #[instruction_set(arm::a32)]
            pub fn $get() -> u32 {
                let value;
                // SAFETY: reading the register has no side effects.
                unsafe {
                    asm!(concat!("mrc p15, 0, {}, ", $reg), out(reg) value,
                        options(nomem, nostack, preserves_flags));
                }
                value
            }

            /// # Safety
            ///
            /// The new configuration has to keep all memory in use accessible and coherent.
            $(#[$set_meta])*
            #[instruction_set(arm::a32)]
            pub unsafe fn $set(value: u32) {
                // SAFETY: the caller upholds the requirements.
                unsafe {
                    asm!(concat!("mcr p15, 0, {}, ", $reg), in(reg) value,
                        options(nostack, preserves_flags));
                }
            }
        )*
    };
}

cp15! {
    #[doc(alias = "armGetCp15Cr")] control, #[doc(alias = "armSetCp15Cr")] set_control = "c1, c0, 0";
    #[doc(alias = "armMpuGetDCacheConfig")] dcache_config, #[doc(alias = "armMpuSetDCacheConfig")] set_dcache_config = "c2, c0, 0";
    #[doc(alias = "armMpuGetICacheConfig")] icache_config, #[doc(alias = "armMpuSetICacheConfig")] set_icache_config = "c2, c0, 1";
    #[doc(alias = "armMpuGetWrBufConfig")] wrbuf_config, #[doc(alias = "armMpuSetWrBufConfig")] set_wrbuf_config = "c3, c0, 0";
    #[doc(alias = "armMpuGetDataPerm")] data_perm, #[doc(alias = "armMpuSetDataPerm")] set_data_perm = "c5, c0, 2";
    #[doc(alias = "armMpuGetCodePerm")] code_perm, #[doc(alias = "armMpuSetCodePerm")] set_code_perm = "c5, c0, 3";
    #[doc(alias = "armMpuGetRegion0")] region0, #[doc(alias = "armMpuSetRegion0")] set_region0 = "c6, c0, 0";
    #[doc(alias = "armMpuGetRegion1")] region1, #[doc(alias = "armMpuSetRegion1")] set_region1 = "c6, c1, 0";
    #[doc(alias = "armMpuGetRegion2")] region2, #[doc(alias = "armMpuSetRegion2")] set_region2 = "c6, c2, 0";
    #[doc(alias = "armMpuGetRegion3")] region3, #[doc(alias = "armMpuSetRegion3")] set_region3 = "c6, c3, 0";
    #[doc(alias = "armMpuGetRegion4")] region4, #[doc(alias = "armMpuSetRegion4")] set_region4 = "c6, c4, 0";
    #[doc(alias = "armMpuGetRegion5")] region5, #[doc(alias = "armMpuSetRegion5")] set_region5 = "c6, c5, 0";
    #[doc(alias = "armMpuGetRegion6")] region6, #[doc(alias = "armMpuSetRegion6")] set_region6 = "c6, c6, 0";
    #[doc(alias = "armMpuGetRegion7")] region7, #[doc(alias = "armMpuSetRegion7")] set_region7 = "c6, c7, 0";
}

/// Stops the processor until an interrupt is raised, even while interrupts are masked.
///
/// This does not let other threads run. Prefer waiting for the interrupt with the scheduler.
#[doc(alias = "armWaitForIrq")]
#[instruction_set(arm::a32)]
pub fn wait_for_irq() {
    // SAFETY: the instruction only pauses the processor.
    unsafe { asm!("mcr p15, 0, {}, c7, c0, 4", in(reg) 0, options(nostack, preserves_flags)) }
}

/// Value of the region registers. `size` is one of the `CP15_PU_*` sizes.
#[doc(alias = "armMpuDefineRegion")]
pub const fn define_region(addr: u32, size: u32) -> u32 {
    (addr & !0xfff) | (size & 0x3e) | CP15_PU_ENABLE
}

#[doc(alias = "armMpuGetRegion")]
pub fn region(id: usize) -> u32 {
    match id & 7 {
        0 => region0(),
        1 => region1(),
        2 => region2(),
        3 => region3(),
        4 => region4(),
        5 => region5(),
        6 => region6(),
        _ => region7(),
    }
}

/// Writes a region register, see [`define_region`].
///
/// # Safety
///
/// As for [`set_region0`].
#[doc(alias = "armMpuSetRegion")]
pub unsafe fn set_region(id: usize, config: u32) {
    let set = match id & 7 {
        0 => set_region0,
        1 => set_region1,
        2 => set_region2,
        3 => set_region3,
        4 => set_region4,
        5 => set_region5,
        6 => set_region6,
        _ => set_region7,
    };
    // SAFETY: the caller upholds the requirements.
    unsafe { set(config) }
}

/// # Safety
///
/// As for [`set_region0`].
#[doc(alias = "armMpuSetRegionAddrSize")]
pub unsafe fn set_region_addr_size(id: usize, addr: u32, size: u32) {
    // SAFETY: the caller upholds the requirements.
    unsafe { set_region(id, define_region(addr, size)) }
}

/// # Safety
///
/// As for [`set_region0`].
#[doc(alias = "armMpuClearRegion")]
pub unsafe fn clear_region(id: usize) {
    // SAFETY: the caller upholds the requirements.
    unsafe { set_region(id, 0) }
}

const fn with_bit(config: u32, id: usize, enable: bool) -> u32 {
    let bit = 1 << (id & 7);
    if enable { config | bit } else { config & !bit }
}

const fn with_perm(config: u32, id: usize, perm: u32) -> u32 {
    let pos = 4 * (id & 7);
    config & !(0xf << pos) | (perm & 0xf) << pos
}

/// # Safety
///
/// As for [`set_region0`].
#[doc(alias = "armMpuSetRegionDCacheEnable")]
pub unsafe fn set_region_dcache(id: usize, enable: bool) {
    // SAFETY: the caller upholds the requirements.
    unsafe { set_dcache_config(with_bit(dcache_config(), id, enable)) }
}

/// # Safety
///
/// As for [`set_region0`].
#[doc(alias = "armMpuSetRegionICacheEnable")]
pub unsafe fn set_region_icache(id: usize, enable: bool) {
    // SAFETY: the caller upholds the requirements.
    unsafe { set_icache_config(with_bit(icache_config(), id, enable)) }
}

/// # Safety
///
/// As for [`set_region0`].
#[doc(alias = "armMpuSetRegionWrBufEnable")]
pub unsafe fn set_region_wrbuf(id: usize, enable: bool) {
    // SAFETY: the caller upholds the requirements.
    unsafe { set_wrbuf_config(with_bit(wrbuf_config(), id, enable)) }
}

/// Sets the data access permission of a region to one of the `CP15_PU_PERM_*` values.
///
/// # Safety
///
/// As for [`set_region0`].
#[doc(alias = "armMpuSetRegionDataPerm")]
pub unsafe fn set_region_data_perm(id: usize, perm: u32) {
    // SAFETY: the caller upholds the requirements.
    unsafe { set_data_perm(with_perm(data_perm(), id, perm)) }
}

/// Sets the instruction fetch permission of a region to one of the `CP15_PU_PERM_*` values.
///
/// # Safety
///
/// As for [`set_region0`].
#[doc(alias = "armMpuSetRegionCodePerm")]
pub unsafe fn set_region_code_perm(id: usize, perm: u32) {
    // SAFETY: the caller upholds the requirements.
    unsafe { set_code_perm(with_perm(code_perm(), id, perm)) }
}
