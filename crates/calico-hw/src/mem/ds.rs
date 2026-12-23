// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Memory that both processors use.

#[cfg(not(target_feature = "v5te"))]
use super::__calico_fill32;
#[cfg(target_feature = "v5te")]
use calico_abi::mm::MM_MAINRAM;
use calico_abi::{env::*, mm_env::*};
use core::mem::MaybeUninit;

/// Zeroes `size` bytes at `addr`.
///
/// # Safety
///
/// The range has to be writable, a multiple of 4 bytes, and must not contain Rust objects.
#[cfg(not(target_feature = "v5te"))]
pub(crate) unsafe fn clear_range(addr: u32, size: u32) {
    // SAFETY: the caller passes a valid range.
    unsafe { __calico_fill32(addr as usize as *mut u32, 0, size as usize) }
}

/// Addresses of the WRAM between the program and the system area at the end.
#[cfg(not(target_feature = "v5te"))]
pub fn free_wram() -> core::ops::Range<u32> {
    unsafe extern "C" {
        static __wram_bss_end: [u8; 0];
        static __sys_start: [u8; 0];
    }
    let addr = |symbol: *const [u8; 0]| symbol as usize as u32;
    addr(&raw const __wram_bss_end)..addr(&raw const __sys_start)
}

/// Gives a buffer cache lines of its own, which the other processor and DMA need.
///
/// Keep such buffers in statics or on the heap. The stack of the main thread of the ARM9 is in
/// DTCM, where nothing else reaches it.
#[derive(Clone, Copy, Default, Debug)]
#[repr(C, align(32))]
pub struct CacheAligned<T>(pub T);

/// Whether the other processor and DMA can reach a buffer in main RAM. The TCMs belong to the ARM9
/// alone.
#[cfg(target_feature = "v5te")]
pub fn is_shared<T>(buffer: *const T) -> bool {
    (MM_MAINRAM..calico_abi::mm::arm9::MM_DTCM).contains(&(buffer as usize as u32))
}

/// Memory that the other processor or a device writes to at any time, like a recording.
///
/// It is reserved for that forever, and the program only reads it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InputBuffer {
    addr: u32,
    words: u32,
}

impl InputBuffer {
    /// Size and alignment of the parts for [`Self::slice`].
    pub const LINE_WORDS: usize = 8;

    /// # Panics
    ///
    /// Panics on the ARM9 if the memory is not in main RAM.
    pub fn new(memory: &'static mut [CacheAligned<[u32; Self::LINE_WORDS]>]) -> Self {
        #[cfg(target_feature = "v5te")]
        {
            assert!(is_shared(memory.as_ptr()), "the buffer has to be in main RAM");
            crate::cache::dcache_flush(memory.as_ptr(), size_of_val(memory));
        }
        Self {
            addr: memory.as_mut_ptr() as usize as u32,
            words: (memory.len() * Self::LINE_WORDS) as u32,
        }
    }

    /// Uses memory that the program manages itself. It can have any number of words.
    ///
    /// # Safety
    ///
    /// `addr` has to be aligned to 4 bytes and visible to the ARM7. The `words` words there have
    /// to stay reserved until the device stops writing to them and no copy of this handle is used
    /// any more. On the ARM9, the caller has to flush the cache lines that they touch first.
    /// [`read`](Self::read) and [`copy_to`](Self::copy_to) drop writes to those lines that are not
    /// in memory yet, so a handle that is used with them needs the lines for itself.
    pub const unsafe fn from_raw(addr: u32, words: u32) -> Self {
        Self { addr, words }
    }

    pub const fn addr(self) -> u32 {
        self.addr
    }

    pub const fn words(self) -> u32 {
        self.words
    }

    /// Part of the buffer, in units of [`Self::LINE_WORDS`].
    ///
    /// # Panics
    ///
    /// Panics if the range does not fit.
    pub const fn slice(self, first: u32, lines: u32) -> Self {
        let len = self.words / Self::LINE_WORDS as u32;
        assert!(first <= len && lines <= len - first);
        let line = Self::LINE_WORDS as u32;
        Self { addr: self.addr + first * line * 4, words: lines * line }
    }

    /// Reads a word that the device wrote.
    ///
    /// # Panics
    ///
    /// Panics if the buffer has no such word.
    pub fn read(self, index: usize) -> u32 {
        let mut word = [0];
        self.copy_to(index, &mut word);
        word[0]
    }

    /// Copies what the device wrote from the word at `start` on.
    ///
    /// # Panics
    ///
    /// Panics if the range does not fit.
    pub fn copy_to(self, start: usize, dst: &mut [u32]) {
        let len = self.words as usize;
        assert!(start <= len && dst.len() <= len - start);
        let src = (self.addr as usize as *const u32).wrapping_add(start);
        // SAFETY: nothing else uses the cache lines of a buffer that is read this way.
        #[cfg(target_feature = "v5te")]
        unsafe {
            crate::cache::dcache_invalidate(src.cast(), size_of_val(dst))
        };
        for (i, word) in dst.iter_mut().enumerate() {
            // SAFETY: the word lies inside the buffer.
            *word = unsafe { src.wrapping_add(i).read_volatile() };
        }
    }
}

/// Structure at a fixed address of shared main RAM.
///
/// Both processors use this memory, so every access is volatile and copies whole values.
#[derive(Clone, Copy)]
pub struct Shared<T>(*mut T);

impl<T: Copy> Shared<T> {
    /// # Safety
    ///
    /// `addr` has to be aligned for `T` and inside memory that is reserved for this purpose. Every
    /// bit pattern has to be a valid `T`.
    pub const unsafe fn at(addr: u32) -> Self {
        Self(addr as usize as *mut T)
    }

    /// # Safety
    ///
    /// As for [`Self::at`].
    pub const unsafe fn from_ptr(ptr: *mut T) -> Self {
        Self(ptr)
    }

    pub const fn as_ptr(self) -> *mut T {
        self.0
    }

    /// Reads the whole value. Use [`shared_field!`](crate::shared_field) for a part of it.
    pub fn read(self) -> T {
        if size_of::<T>() <= Self::DIRECT {
            // SAFETY: `at` requires valid memory where every bit pattern is a `T`.
            return unsafe { self.0.read_volatile() };
        }
        let mut value = MaybeUninit::uninit();
        // SAFETY: as above, and the units cover the whole value.
        unsafe {
            match align_of::<T>() {
                1 => copy_units::<u8, T>(self.0, value.as_mut_ptr()),
                2 => copy_units::<u16, T>(self.0, value.as_mut_ptr()),
                _ => copy_units::<u32, T>(self.0, value.as_mut_ptr()),
            }
            value.assume_init()
        }
    }

    pub fn write(self, value: T) {
        // SAFETY: `at` requires valid memory that holds nothing else.
        unsafe {
            if size_of::<T>() <= Self::DIRECT {
                return self.0.write_volatile(value);
            }
            match align_of::<T>() {
                1 => copy_units::<u8, T>(&value, self.0),
                2 => copy_units::<u16, T>(&value, self.0),
                _ => copy_units::<u32, T>(&value, self.0),
            }
        }
    }

    /// Largest size in bytes that is worth a single access. The compiler turns those into one load
    /// or store per field, each with an address of its own.
    const DIRECT: usize = 16;
}

/// # Safety
///
/// Both pointers have to be valid for a `T`, whose size is a multiple of the one of `U`.
unsafe fn copy_units<U, T>(src: *const T, dst: *mut T) {
    let (src, dst) = (src.cast::<MaybeUninit<U>>(), dst.cast::<MaybeUninit<U>>());
    for i in 0..size_of::<T>() / size_of::<U>() {
        // SAFETY: the unit lies inside the value.
        unsafe { dst.add(i).write_volatile(src.add(i).read_volatile()) };
    }
}

impl<T: Copy> Shared<T> {
    /// Replaces the value with raw bytes, which have to be as many as `T` has.
    pub fn write_bytes(self, bytes: &[u8]) {
        assert_eq!(bytes.len(), size_of::<T>());
        for (i, byte) in bytes.iter().enumerate() {
            // SAFETY: the byte lies inside the value, and `at` requires that every bit pattern is
            // a `T`.
            unsafe { self.0.cast::<u8>().add(i).write_volatile(*byte) }
        }
    }
}

/// Names one field of a [`Shared`] structure as a [`Shared`] value of its own.
#[macro_export]
macro_rules! shared_field {
    ($shared:expr, $($field:tt)+) => {{
        let base = $crate::mem::Shared::as_ptr($shared);
        // SAFETY: the field lies inside the structure, so it has the same guarantees.
        #[allow(unsafe_code)]
        unsafe {
            $crate::mem::Shared::from_ptr(&raw mut (*base).$($field)+)
        }
    }};
}

macro_rules! shared {
    ($($(#[$meta:meta])* $name:ident: $ty:ty = $addr:expr;)*) => {
        $(
            $(#[$meta])*
            // SAFETY: the memory map reserves this address for the structure, which only has
            // integer fields.
            pub const $name: Shared<$ty> = unsafe { Shared::at($addr) };
        )*
    };
}

shared! {
    #[doc(alias = "g_envAppNdsHeader")]
    APP_NDS_HEADER: NdsHeader = MM_ENV_APP_NDS_HEADER;
    #[doc(alias = "g_envCardNdsHeader")]
    CARD_NDS_HEADER: NdsHeader = MM_ENV_CARD_NDS_HEADER;
    #[doc(alias = "g_envAppTwlHeader")]
    APP_TWL_HEADER: TwlHeader = MM_ENV_APP_TWL_HEADER;
    #[doc(alias = "g_envCardTwlHeader")]
    CARD_TWL_HEADER: TwlHeader = MM_ENV_CARD_TWL_HEADER;
    #[doc(alias = "g_envNdsArgvHeader")]
    ARGV_HEADER: NdsArgvHeader = MM_ENV_ARGV_HEADER;
    #[doc(alias = "g_envNdsBootstub")]
    BOOTSTUB: NdsBootstubHeader = MM_ENV_HB_BOOTSTUB;
    #[doc(alias = "g_envFwBootInfo")]
    FW_BOOT_INFO: FwBootInfo = MM_ENV_FW_BOOT_INFO;
    #[doc(alias = "g_envBootParam")]
    BOOT_PARAM: BootParam = MM_ENV_BOOT_PARAM;
    #[doc(alias = "g_envUserSettings")]
    USER_SETTINGS: UserSettings = MM_ENV_USER_SETTINGS;
    #[doc(alias = "g_envExtraInfo")]
    EXTRA_INFO: ExtraInfo = MM_ENV_FREE_FDA0;
    #[doc(alias = "g_envTwlSecureInfo")]
    TWL_SECURE_INFO: TwlSecureInfo = MM_ENV_TWL_HWINFO_S;
    #[doc(alias = "g_envTwlNormalInfo")]
    TWL_NORMAL_INFO: TwlNormalInfo = MM_ENV_TWL_HWINFO_N;
    #[doc(alias = "g_envTwlWlFirmInfo")]
    TWL_WL_FIRM_INFO: TwlWlFirmInfo = MM_ENV_TWL_WLFIRM_INFO;
    #[doc(alias = "g_envTwlDeviceList")]
    TWL_DEVICE_LIST: TwlDeviceList = MM_ENV_TWL_DEVICE_LIST;
    #[doc(alias = "g_envTwlResetFlags")]
    TWL_RESET_FLAGS: TwlResetFlags = MM_ENV_TWL_RESET_FLAGS;
    #[doc(alias = "g_scfgBackup")]
    SCFG_BACKUP: ScfgBackup = MM_ENV_TWL_SCFG_BACKUP;
    TRANSFER: TransferRegion = MM_ENV_FREE_FF60;
    DEBUG_BUFFER: DebugBuffer = MM_ENV_FREE_D000;
}
