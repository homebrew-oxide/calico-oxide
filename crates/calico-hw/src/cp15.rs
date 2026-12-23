// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! System control processor and memory protection unit of the ARM9.

use calico_abi::cp15::CP15_PU_ENABLE;
use core::arch::asm;

macro_rules! cp15 {
    ($($get:ident $get_alias:literal, $set:ident $set_alias:literal = $reg:literal;)*) => {
        $(
            #[doc(alias = $get_alias)]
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
            #[doc(alias = $set_alias)]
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
    control "armGetCp15Cr", set_control "armSetCp15Cr" = "c1, c0, 0";
    dcache_config "armMpuGetDCacheConfig", set_dcache_config "armMpuSetDCacheConfig" = "c2, c0, 0";
    icache_config "armMpuGetICacheConfig", set_icache_config "armMpuSetICacheConfig" = "c2, c0, 1";
    wrbuf_config "armMpuGetWrBufConfig", set_wrbuf_config "armMpuSetWrBufConfig" = "c3, c0, 0";
    data_perm "armMpuGetDataPerm", set_data_perm "armMpuSetDataPerm" = "c5, c0, 2";
    code_perm "armMpuGetCodePerm", set_code_perm "armMpuSetCodePerm" = "c5, c0, 3";
    region0 "armMpuGetRegion0", set_region0 "armMpuSetRegion0" = "c6, c0, 0";
    region1 "armMpuGetRegion1", set_region1 "armMpuSetRegion1" = "c6, c1, 0";
    region2 "armMpuGetRegion2", set_region2 "armMpuSetRegion2" = "c6, c2, 0";
    region3 "armMpuGetRegion3", set_region3 "armMpuSetRegion3" = "c6, c3, 0";
    region4 "armMpuGetRegion4", set_region4 "armMpuSetRegion4" = "c6, c4, 0";
    region5 "armMpuGetRegion5", set_region5 "armMpuSetRegion5" = "c6, c5, 0";
    region6 "armMpuGetRegion6", set_region6 "armMpuSetRegion6" = "c6, c6, 0";
    region7 "armMpuGetRegion7", set_region7 "armMpuSetRegion7" = "c6, c7, 0";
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
