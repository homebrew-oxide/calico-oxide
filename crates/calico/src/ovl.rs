// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Parts of the program that are loaded when they are needed, often to the same address.
//!
//! The linker script places them, and the packing tool stores them as files of the ROM.

#![allow(unsafe_code)]

use crate::nitrorom::{self, Error};
use calico_abi::{env::NdsOverlay, mm::MM_MAINRAM};
use calico_hw::{cache, mem::APP_NDS_HEADER, shared_field};

/// Overlay of the program.
#[doc(alias = "OvlParams")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Overlay(NdsOverlay);

type ConstructorFn = unsafe extern "C" fn();

impl Overlay {
    /// Looks an overlay up in the ROM of the program, see [`nitrorom::open_self`].
    #[doc(alias = "ovlInit")]
    pub fn find(id: u32) -> Result<Self, Error> {
        let size = size_of::<NdsOverlay>() as u32;
        if id >= shared_field!(APP_NDS_HEADER, arm9_ovl_size).read() / size {
            return Err(Error::NotFound);
        }
        let mut raw = [[0; 4]; 8];
        let rom = nitrorom::open_self()?;
        let table = shared_field!(APP_NDS_HEADER, arm9_ovl_rom_offset).read();
        rom.read(table + id * size, raw.as_flattened_mut())?;
        let [
            overlay_id,
            ram_address,
            load_size,
            bss_size,
            ctors_start,
            ctors_end,
            file_id,
            reserved,
        ] = raw.map(u32::from_le_bytes);
        Ok(Self(NdsOverlay {
            overlay_id,
            ram_address,
            load_size,
            bss_size,
            ctors_start,
            ctors_end,
            file_id,
            reserved,
        }))
    }

    pub fn params(&self) -> &NdsOverlay {
        &self.0
    }

    /// Copies the overlay into place without running its constructors.
    ///
    /// # Safety
    ///
    /// The memory of the overlay must not be in use, neither by another overlay nor by the heap.
    #[doc(alias = "ovlLoadInPlace")]
    pub unsafe fn load(&self) -> Result<(), Error> {
        let NdsOverlay { ram_address, load_size, bss_size, .. } = self.0;
        let size = load_size as usize + bss_size as usize;
        if ram_address == 0 || size == 0 {
            return Ok(());
        }
        // SAFETY: the linker script reserved this memory, and the caller does not use it.
        let memory =
            unsafe { core::slice::from_raw_parts_mut(ram_address as usize as *mut u8, size) };
        let (code, bss) = memory.split_at_mut(load_size as usize);
        if !code.is_empty() {
            let file_id = u16::try_from(self.0.file_id).map_err(|_| Error::NotFound)?;
            nitrorom::open_self()?.read_file(file_id, 0, code)?;
        }
        bss.fill(0);
        if ram_address >= MM_MAINRAM {
            cache::dcache_flush(memory.as_ptr(), size);
            cache::icache_invalidate_all();
        }
        Ok(())
    }

    /// Runs the constructors of the overlay.
    ///
    /// # Safety
    ///
    /// The overlay has to be loaded and not active yet.
    #[doc(alias = "ovlActivate")]
    pub unsafe fn activate(&self) {
        // SAFETY: the table lies in the overlay, which is loaded.
        for f in unsafe { constructors(self.0.ctors_start, self.0.ctors_end) } {
            // SAFETY: constructors expect to run once after loading.
            unsafe { f() };
        }
    }

    /// Runs the destructors of the overlay, the last one first.
    ///
    /// # Safety
    ///
    /// The overlay has to be active, and nothing may use it afterwards.
    #[doc(alias = "ovlDeactivate")]
    pub unsafe fn deactivate(&self) {
        // The destructors come after the constructors. The two lowest bits of the field are flags.
        // SAFETY: the table lies in the overlay, which is loaded.
        for f in unsafe { constructors(self.0.ctors_end, self.0.reserved & !3) }.iter().rev() {
            // SAFETY: destructors expect to run once.
            unsafe { f() };
        }
    }

    /// Loads the overlay and runs its constructors.
    ///
    /// # Safety
    ///
    /// As for [`Self::load`].
    #[doc(alias = "ovlLoadAndActivate")]
    pub unsafe fn load_and_activate(&self) -> Result<(), Error> {
        // SAFETY: the caller upholds the requirements, and `load` succeeded before `activate`.
        unsafe {
            self.load()?;
            self.activate();
        }
        Ok(())
    }
}

/// # Safety
///
/// The addresses have to delimit a table of functions in memory that is loaded.
#[doc(alias = "OvlStaticFn")]
unsafe fn constructors<'a>(start: u32, end: u32) -> &'a [ConstructorFn] {
    let count = end.saturating_sub(start) as usize / size_of::<ConstructorFn>();
    if count == 0 {
        return &[];
    }
    // SAFETY: the caller passes a valid table.
    unsafe { core::slice::from_raw_parts(start as usize as *const ConstructorFn, count) }
}
