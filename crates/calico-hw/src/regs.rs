// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Typed access to memory-mapped registers.

use calico_abi::{io::*, mm::MM_IO};

/// Register that is safe to read and write with any value.
#[derive(Clone, Copy)]
pub struct Reg<T>(*mut T);

impl<T> Reg<T> {
    /// Bus address, for DMA.
    pub fn addr(self) -> u32 {
        self.0 as usize as u32
    }
}

impl<T: Copy> Reg<T> {
    /// # Safety
    ///
    /// `offset` has to name a register of the current processor that is aligned for `T`, and no
    /// value written to it may break memory safety. Registers that start a DMA transfer, remap
    /// memory in use or switch interrupts on behind the kernel's back do not qualify.
    #[doc(alias = "MK_REG")]
    pub const unsafe fn at(offset: u32) -> Self {
        Self((MM_IO + offset) as usize as *mut T)
    }

    #[inline(always)]
    pub fn read(self) -> T {
        // SAFETY: `at` requires a valid register address.
        unsafe { self.0.read_volatile() }
    }

    #[inline(always)]
    pub fn write(self, value: T) {
        // SAFETY: `at` requires a valid register address where every value is harmless.
        unsafe { self.0.write_volatile(value) }
    }

    /// Reads the register, changes the value and writes it back. Mask interrupts around this if a
    /// handler uses the same register.
    #[inline(always)]
    pub fn modify(self, f: impl FnOnce(T) -> T) {
        self.write(f(self.read()));
    }
}

macro_rules! regs {
    ($($(#[$meta:meta])* $name:ident: $ty:ty = $offset:expr;)*) => {
        $(
            $(#[$meta])*
            // SAFETY: the offset is a register of this processor whose values cannot corrupt
            // memory.
            pub const $name: Reg<$ty> = unsafe { Reg::at($offset) };
        )*
    };
}

regs! {
    REG_DISPSTAT: u16 = IO_DISPSTAT;
    REG_VCOUNT: u16 = IO_VCOUNT;
    REG_KEYINPUT: u16 = IO_KEYINPUT;
    REG_KEYCNT: u16 = IO_KEYCNT;
}

#[cfg(not(calico_gba))]
regs! {
    REG_PXI_SYNC: u16 = IO_PXI_SYNC;
    REG_PXI_CNT: u32 = IO_PXI_CNT;
    REG_PXI_SEND: u32 = IO_PXI_SEND;
    REG_PXI_RECV: u32 = IO_PXI_RECV;
    REG_EXMEMCNT: u16 = IO_EXMEMCNT;

    REG_NTRCARD_CNT: u16 = IO_NTRCARD_CNT;
    REG_NTRCARD_SPIDATA: u16 = IO_NTRCARD_SPIDATA;
    REG_NTRCARD_ROMCNT: u32 = IO_NTRCARD_ROMCNT;
    /// Big endian.
    REG_NTRCARD_ROMCMD: u64 = IO_NTRCARD_ROMCMD;
    REG_NTRCARD_ROMCMD_HI: u32 = IO_NTRCARD_ROMCMD;
    REG_NTRCARD_ROMCMD_LO: u32 = IO_NTRCARD_ROMCMD + 4;
    REG_NTRCARD_SEED0_LO: u32 = IO_NTRCARD_SEED0_LO;
    REG_NTRCARD_SEED1_LO: u32 = IO_NTRCARD_SEED1_LO;
    REG_NTRCARD_SEED0_HI: u16 = IO_NTRCARD_SEED0_HI;
    REG_NTRCARD_SEED1_HI: u16 = IO_NTRCARD_SEED1_HI;
    REG_NTRCARD_FIFO: u32 = IO_NTRCARD_FIFO;

    /// Character output of the no$gba debugger, which other emulators have as well.
    REG_EMULATOR_CHAR: u8 = 0xff_fa1c;

    REG_SCFG_ROM: u32 = IO_SCFG_ROM;
    REG_SCFG_CLK: u16 = IO_SCFG_CLK;
    REG_SCFG_MC: u16 = IO_SCFG_MC;
}

/// Feature switches of the DSi.
///
/// # Safety
///
/// The register can take away main RAM and hardware blocks that are in use.
#[cfg(not(calico_gba))]
#[doc(alias = "REG_SCFG_EXT")]
pub const unsafe fn scfg_ext() -> Reg<u32> {
    // SAFETY: the register exists. The caller only removes what nothing uses.
    unsafe { Reg::at(IO_SCFG_EXT) }
}

/// Registers that map the additional WRAM of the DSi, which can hold code and data in use.
#[cfg(not(calico_gba))]
pub mod mbk {
    use super::*;

    macro_rules! mbk {
        ($($(#[$meta:meta])* $name:ident($($slot:ident < $count:literal)?): $ty:ty = $offset:expr;)*) => {
            $(
                $(#[$meta])*
                ///
                /// # Safety
                ///
                /// Memory in use must stay where it is.
                pub const unsafe fn $name($($slot: usize)?) -> Reg<$ty> {
                    $(assert!($slot < $count);)?
                    // SAFETY: the register exists. The caller keeps memory in use mapped.
                    unsafe { Reg::at($offset) }
                }
            )*
        };
    }

    mbk! {
        /// Owner and place of a slot of WRAM A.
        #[doc(alias = "REG_MBK_SLOT_Ax")]
        slot_a(slot < 4): u8 = io_mbk_slot_ax(slot as u32);
        /// Owner and place of a slot of WRAM B.
        #[doc(alias = "REG_MBK_SLOT_Bx")]
        slot_b(slot < 8): u8 = io_mbk_slot_bx(slot as u32);
        /// Owner and place of a slot of WRAM C.
        #[doc(alias = "REG_MBK_SLOT_Cx")]
        slot_c(slot < 8): u8 = io_mbk_slot_cx(slot as u32);
        /// Address range of WRAM A for this processor.
        #[doc(alias = "REG_MBK_MAP_A")]
        map_a(): u32 = IO_MBK_MAP_A;
        /// Address range of WRAM B for this processor.
        #[doc(alias = "REG_MBK_MAP_B")]
        map_b(): u32 = IO_MBK_MAP_B;
        /// Address range of WRAM C for this processor.
        #[doc(alias = "REG_MBK_MAP_C")]
        map_c(): u32 = IO_MBK_MAP_C;
        /// Slots that the ARM9 cannot reconfigure.
        #[doc(alias = "REG_MBK_SLOTWRPROT")]
        slot_write_protect(): u32 = IO_MBK_SLOTWRPROT;
    }
}

/// Low half of a timer: the counter when read, the reload value when written.
#[doc(alias = "REG_TMxCNT_L")]
pub const fn timer_count(channel: usize) -> Reg<u16> {
    assert!(channel < 4);
    // SAFETY: there are four timers, and they only count and raise interrupts.
    unsafe { Reg::at(io_tmxcnt(channel as u32)) }
}

/// Control half of a timer.
#[doc(alias = "REG_TMxCNT_H")]
pub const fn timer_control(channel: usize) -> Reg<u16> {
    assert!(channel < 4);
    // SAFETY: as for `timer_count`.
    unsafe { Reg::at(io_tmxcnt(channel as u32) + 2) }
}

/// Both halves of a timer.
#[doc(alias = "REG_TMxCNT")]
pub const fn timer(channel: usize) -> Reg<u32> {
    assert!(channel < 4);
    // SAFETY: as for `timer_count`.
    unsafe { Reg::at(io_tmxcnt(channel as u32)) }
}

#[cfg(target_feature = "v5te")]
pub use arm9::*;
#[cfg(target_feature = "v5te")]
mod arm9 {
    use super::*;
    use calico_abi::io::arm9::*;

    regs! {
        REG_POWCNT: u16 = IO_POWCNT9;
        REG_POSTFLG: u8 = IO_POSTFLG9;
        REG_SCFG_JTAG: u16 = IO_SCFG_RST;
        REG_VRAMCNT_ABCD: u32 = IO_VRAMCNT_A;
        REG_VRAMCNT_AB: u16 = IO_VRAMCNT_A;
        REG_VRAMCNT_CD: u16 = IO_VRAMCNT_C;
        REG_VRAMCNT_A: u8 = IO_VRAMCNT_A;
        REG_VRAMCNT_B: u8 = IO_VRAMCNT_B;
        REG_VRAMCNT_C: u8 = IO_VRAMCNT_C;
        REG_VRAMCNT_D: u8 = IO_VRAMCNT_D;
        REG_VRAMCNT_EF: u16 = IO_VRAMCNT_E;
        REG_VRAMCNT_E: u8 = IO_VRAMCNT_E;
        REG_VRAMCNT_F: u8 = IO_VRAMCNT_F;
        REG_VRAMCNT_G: u8 = IO_VRAMCNT_G;
        REG_VRAMCNT_HI: u16 = IO_VRAMCNT_H;
        REG_VRAMCNT_H: u8 = IO_VRAMCNT_H;
        REG_VRAMCNT_I: u8 = IO_VRAMCNT_I;
        REG_DISPCNT_A: u32 = IO_GFX_A + IO_DISPCNT;
        REG_DISPCNT_B: u32 = IO_GFX_B + IO_DISPCNT;
        REG_MASTER_BRIGHT_A: u16 = IO_GFX_A + IO_MASTER_BRIGHT;
        REG_MASTER_BRIGHT_B: u16 = IO_GFX_B + IO_MASTER_BRIGHT;
    }

    /// Halfword of a 2D engine (`engine` 0 or 1) at `offset` within its register block.
    pub const fn gfx(engine: usize, offset: u32) -> Reg<u16> {
        assert!(engine < 2 && offset < IO_TVOUTCNT && offset & 1 == 0);
        // SAFETY: the 2D engines only read memory. The capture unit writes to VRAM, which holds no
        // Rust objects.
        unsafe { Reg::at(IO_GFX_B * engine as u32 + offset) }
    }
}

#[cfg(not(any(target_feature = "v5te", calico_gba)))]
pub use arm7::*;
#[cfg(not(any(target_feature = "v5te", calico_gba)))]
mod arm7 {
    use super::*;
    use calico_abi::io::arm7::*;

    regs! {
        REG_POWCNT: u16 = IO_POWCNT7;
        REG_POSTFLG: u8 = IO_POSTFLG7;
        REG_EXMEMCNT2: u16 = IO_EXMEMCNT2;
        REG_RCNT: u16 = IO_RCNT;
        REG_RCNT_EXT: u16 = IO_RCNT_EXT;
        REG_RCNT_RTC: u16 = IO_RCNT_RTC;
        REG_SPICNT: u16 = IO_SPICNT;
        REG_SPIDATA: u16 = IO_SPIDATA;
        REG_VRAMSTAT: u8 = IO_VRAMSTAT;
        REG_WRAMSTAT: u8 = IO_WRAMSTAT;
        REG_GPIO_CNT: u16 = IO_GPIO_CNT;
        REG_GPIO_IRQ: u16 = IO_GPIO_IRQ;
        REG_GPIO_WL: u16 = IO_GPIO_WL;
        REG_I2C_DATA: u8 = IO_I2C_DATA;
        REG_I2C_CNT: u8 = IO_I2C_CNT;
        REG_SCFG_A9ROM: u8 = IO_SCFG_ROM;
        REG_SCFG_A7ROM: u8 = IO_SCFG_ROM + 1;
        REG_SCFG_RST: u16 = IO_SCFG_JTAG;
        REG_SCFG_MCINS: u16 = IO_SCFG_MCINS;
        REG_SCFG_MCREM: u16 = IO_SCFG_MCREM;
        REG_SCFG_WL: u8 = IO_SCFG_WL;
        REG_SCFG_OP: u8 = IO_SCFG_OP;
        /// Number that is unique to the console.
        REG_OTP_CID: u64 = IO_OTP_CID;
        REG_OTP_ERROR: u8 = IO_OTP_ERROR;
        REG_AES_CNT: u32 = IO_AES_CNT;
        REG_AES_LEN: u32 = IO_AES_LEN;
        REG_AES_WRFIFO: u32 = IO_AES_WRFIFO;
        REG_AES_RDFIFO: u32 = IO_AES_RDFIFO;

        REG_SOUNDCNT: u16 = IO_SOUNDCNT;
        REG_SOUNDCNTVOL: u8 = IO_SOUNDCNT;
        REG_SOUNDBIAS: u16 = IO_SOUNDBIAS;
        REG_SNDCAPCNT: u16 = io_sndcapxcnt(0);
        REG_SNDEXCNT: u16 = IO_SNDEXCNT;
        REG_MICEX_CNT: u16 = IO_MICEX_CNT;
        REG_MICEX_DATA: u32 = IO_MICEX_DATA;
    }

    macro_rules! indexed {
        ($($(#[$meta:meta])* $name:ident($($i:ident < $count:literal),+): $ty:ty = $offset:expr;)*) => {
            $(
                $(#[$meta])*
                pub const fn $name($($i: usize),+) -> Reg<$ty> {
                    $(assert!($i < $count);)+
                    // SAFETY: the register exists, and no value of it writes to memory.
                    unsafe { Reg::at($offset) }
                }
            )*
        };
        (unsafe $($(#[$meta:meta])* $name:ident($i:ident < $count:literal): $ty:ty = $offset:expr;)*) => {
            $(
                $(#[$meta])*
                pub const unsafe fn $name($i: usize) -> Reg<$ty> {
                    assert!($i < $count);
                    // SAFETY: the register exists. The caller takes care of the memory.
                    unsafe { Reg::at($offset) }
                }
            )*
        };
    }

    indexed! {
        /// Word of the initial counter or nonce.
        #[doc(alias = "REG_AES_IV")]
        aes_iv(word < 4): u32 = IO_AES_IV + 4 * word as u32;
        /// Word of the message authentication code.
        #[doc(alias = "REG_AES_MAC")]
        aes_mac(word < 4): u32 = IO_AES_MAC + 4 * word as u32;
        /// Word of the key in a slot.
        #[doc(alias = "REG_AES_SLOTxKEY")]
        aes_slot_key(slot < 4, word < 4): u32 = io_aes_slotxkey(slot as u32) + 4 * word as u32;
        /// Word of the first half that the key in a slot is made from.
        #[doc(alias = "REG_AES_SLOTxX")]
        aes_slot_x(slot < 4, word < 4): u32 = io_aes_slotxx(slot as u32) + 4 * word as u32;
        /// Word of the second half. Writing the last word makes the key.
        #[doc(alias = "REG_AES_SLOTxY")]
        aes_slot_y(slot < 4, word < 4): u32 = io_aes_slotxy(slot as u32) + 4 * word as u32;

        #[doc(alias = "REG_SOUNDxCNT")]
        sound_cnt(ch < 16): u32 = io_soundxcnt(ch as u32);
        #[doc(alias = "REG_SOUNDxVOL")]
        sound_vol(ch < 16): u16 = io_soundxcnt(ch as u32);
        #[doc(alias = "REG_SOUNDxPAN")]
        sound_pan(ch < 16): u8 = io_soundxcnt(ch as u32) + 2;
        #[doc(alias = "REG_SOUNDxTMR")]
        sound_timer(ch < 16): u16 = io_soundxtmr(ch as u32);
        #[doc(alias = "REG_SNDCAPxCNT")]
        sound_capture_cnt(cap < 2): u8 = io_sndcapxcnt(cap as u32);
    }

    indexed! { unsafe
        /// Address of the samples.
        ///
        /// # Safety
        ///
        /// The samples have to stay in place while the channel plays them.
        #[doc(alias = "REG_SOUNDxSAD")]
        sound_source(ch < 16): u32 = io_soundxsad(ch as u32);
        /// Loop start in words.
        ///
        /// # Safety
        ///
        /// It has to be inside the samples.
        #[doc(alias = "REG_SOUNDxPNT")]
        sound_loop_start(ch < 16): u16 = io_soundxpnt(ch as u32);
        /// Number of words after the loop start.
        ///
        /// # Safety
        ///
        /// It has to stay inside the samples.
        #[doc(alias = "REG_SOUNDxLEN")]
        sound_len(ch < 16): u32 = io_soundxlen(ch as u32);
        /// Address that a capture unit writes to.
        ///
        /// # Safety
        ///
        /// The buffer has to belong to the caller while the unit runs.
        #[doc(alias = "REG_SNDCAPxDAD")]
        sound_capture_dest(cap < 2): u32 = io_sndcapxdad(cap as u32);
        /// Size of the capture buffer in words.
        ///
        /// # Safety
        ///
        /// As for [`sound_capture_dest`].
        #[doc(alias = "REG_SNDCAPxLEN")]
        sound_capture_len(cap < 2): u16 = io_sndcapxlen(cap as u32);
    }

    const TMIO_BASES: [u32; 2] = [IO_TMIO0_BASE, IO_TMIO1_BASE];

    /// Halfword of an SD host controller.
    pub const fn tmio(controller: usize, offset: u32) -> Reg<u16> {
        assert!(offset <= 0x108 && offset & 1 == 0);
        // SAFETY: the controllers only move data through their FIFOs.
        unsafe { Reg::at(TMIO_BASES[controller] + offset) }
    }

    /// Word of an SD host controller. Only reads work reliably.
    pub const fn tmio32(controller: usize, offset: u32) -> Reg<u32> {
        assert!(offset <= 0x108 && offset & 3 == 0);
        // SAFETY: as for `tmio`.
        unsafe { Reg::at(TMIO_BASES[controller] + offset) }
    }

    /// Register of the wireless hardware of the DS.
    #[doc(alias = "MWL_REG")]
    pub const fn mwl(offset: u16) -> Reg<u16> {
        assert!(offset < 0x1000 && offset & 1 == 0);
        // SAFETY: the hardware only accesses its own RAM.
        unsafe { Reg::at(IO_MITSUMI_WS1 + offset as u32) }
    }

    /// Halfword of the RAM of the wireless hardware of the DS.
    #[doc(alias("MWL_MAC_RAM_ADDR", "g_mwlMacVars"))]
    pub const fn mwl_ram(offset: u32) -> Reg<u16> {
        assert!(offset < 0x2000 && offset & 1 == 0);
        // SAFETY: the RAM holds no Rust objects.
        unsafe { Reg::at(IO_MITSUMI_WS0 + 0x4000 + offset) }
    }

    /// 32-bit FIFO of an SD host controller.
    pub const fn tmio_fifo(controller: usize) -> Reg<u32> {
        // SAFETY: as for `tmio`.
        unsafe { Reg::at([IO_TMIO0_FIFO, IO_TMIO1_FIFO][controller]) }
    }
}
