// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

pub const IO_DISPSTAT: u32 = 0x004;

pub const IO_VCOUNT: u32 = 0x006;

#[doc(alias = "IO_DMAxSAD")]
pub const fn io_dmaxsad(x: u32) -> u32 {
    0x0b0 + 0xc * (x)
}

#[doc(alias = "IO_DMAxDAD")]
pub const fn io_dmaxdad(x: u32) -> u32 {
    0x0b4 + 0xc * (x)
}

#[doc(alias = "IO_DMAxCNT")]
pub const fn io_dmaxcnt(x: u32) -> u32 {
    0x0b8 + 0xc * (x)
}

#[doc(alias = "IO_TMxCNT")]
pub const fn io_tmxcnt(x: u32) -> u32 {
    0x100 + 0x4 * (x)
}

pub const IO_KEYINPUT: u32 = 0x130;

pub const IO_KEYCNT: u32 = 0x132;

pub const IO_PXI_SYNC: u32 = 0x180;

pub const IO_PXI_CNT: u32 = 0x184;

pub const IO_PXI_SEND: u32 = 0x188;

/// LOL NINTENDO WHY ISN'T THIS 18C
pub const IO_PXI_RECV: u32 = 0x100000;

pub const IO_NTRCARD_CNT: u32 = 0x1a0;

pub const IO_NTRCARD_SPIDATA: u32 = 0x1a2;

pub const IO_NTRCARD_ROMCNT: u32 = 0x1a4;

pub const IO_NTRCARD_ROMCMD: u32 = 0x1a8;

pub const IO_NTRCARD_SEED0_LO: u32 = 0x1b0;

pub const IO_NTRCARD_SEED1_LO: u32 = 0x1b4;

pub const IO_NTRCARD_SEED0_HI: u32 = 0x1b8;

pub const IO_NTRCARD_SEED1_HI: u32 = 0x1ba;

/// LOL NINTENDO THIS COULD'VE BEEN 1BC
pub const IO_NTRCARD_FIFO: u32 = 0x100010;

pub const IO_EXMEMCNT: u32 = 0x204;

pub const IO_IME: u32 = 0x208;

pub const IO_IE: u32 = 0x210;

pub const IO_IF: u32 = 0x214;

pub const IO_CARD2: u32 = 0x2000;

pub const IO_SCFG_ROM: u32 = 0x4000;

pub const IO_SCFG_CLK: u32 = 0x4004;

pub const IO_SCFG_EXT: u32 = 0x4008;

pub const IO_SCFG_MC: u32 = 0x4010;

/// aka MBK1
#[doc(alias = "IO_MBK_SLOT_Ax")]
pub const fn io_mbk_slot_ax(x: u32) -> u32 {
    0x4040 + (x)
}

/// aka MBK2/3
#[doc(alias = "IO_MBK_SLOT_Bx")]
pub const fn io_mbk_slot_bx(x: u32) -> u32 {
    0x4044 + (x)
}

/// aka MBK4/5
#[doc(alias = "IO_MBK_SLOT_Cx")]
pub const fn io_mbk_slot_cx(x: u32) -> u32 {
    0x404c + (x)
}

/// aka MBK6
pub const IO_MBK_MAP_A: u32 = 0x4054;

/// aka MBK7
pub const IO_MBK_MAP_B: u32 = 0x4058;

/// aka MBK8
pub const IO_MBK_MAP_C: u32 = 0x405c;

/// aka MBK9
pub const IO_MBK_SLOTWRPROT: u32 = 0x4060;

pub const IO_NDMAGCNT: u32 = 0x4100;

#[doc(alias = "IO_NDMAxSAD")]
pub const fn io_ndmaxsad(x: u32) -> u32 {
    0x4104 + 0x1c * (x)
}

#[doc(alias = "IO_NDMAxDAD")]
pub const fn io_ndmaxdad(x: u32) -> u32 {
    0x4108 + 0x1c * (x)
}

#[doc(alias = "IO_NDMAxTCNT")]
pub const fn io_ndmaxtcnt(x: u32) -> u32 {
    0x410c + 0x1c * (x)
}

#[doc(alias = "IO_NDMAxWCNT")]
pub const fn io_ndmaxwcnt(x: u32) -> u32 {
    0x4110 + 0x1c * (x)
}

#[doc(alias = "IO_NDMAxBCNT")]
pub const fn io_ndmaxbcnt(x: u32) -> u32 {
    0x4114 + 0x1c * (x)
}

#[doc(alias = "IO_NDMAxFDATA")]
pub const fn io_ndmaxfdata(x: u32) -> u32 {
    0x4118 + 0x1c * (x)
}

#[doc(alias = "IO_NDMAxCNT")]
pub const fn io_ndmaxcnt(x: u32) -> u32 {
    0x411c + 0x1c * (x)
}

/// Values that only apply to the ARM7.
pub mod arm7 {
    #[allow(unused_imports)]
    use super::*;

    /// Inherited from GBA (SC/SD/SI/SO lines). On DS only meaningful in GPIO mode (no SIO, no JOY). RTC IRQ is connected to SI.
    pub const IO_RCNT: u32 = 0x134;

    /// 8 extra GPIO lines (input-only), added to above. X/Y buttons are connected here.
    pub const IO_RCNT_EXT: u32 = 0x136;

    /// 8 more GPIO lines (input/output, bottom 3 of which are used to bitbang the RTC IC).
    pub const IO_RCNT_RTC: u32 = 0x138;

    pub const IO_SPICNT: u32 = 0x1c0;

    pub const IO_SPIDATA: u32 = 0x1c2;

    pub const IO_EXMEMCNT2: u32 = 0x206;

    pub const IO_IE2: u32 = 0x218;

    pub const IO_IF2: u32 = 0x21C;

    pub const IO_VRAMSTAT: u32 = 0x240;

    pub const IO_WRAMSTAT: u32 = 0x241;

    pub const IO_POSTFLG7: u32 = 0x300;

    pub const IO_HALTCNT: u32 = 0x301;

    pub const IO_POWCNT7: u32 = 0x304;

    pub const IO_BIOSPROT: u32 = 0x308;

    #[doc(alias = "IO_SOUNDxCNT")]
    pub const fn io_soundxcnt(x: u32) -> u32 {
        0x400 + 0x10 * (x)
    }

    #[doc(alias = "IO_SOUNDxSAD")]
    pub const fn io_soundxsad(x: u32) -> u32 {
        0x404 + 0x10 * (x)
    }

    #[doc(alias = "IO_SOUNDxTMR")]
    pub const fn io_soundxtmr(x: u32) -> u32 {
        0x408 + 0x10 * (x)
    }

    #[doc(alias = "IO_SOUNDxPNT")]
    pub const fn io_soundxpnt(x: u32) -> u32 {
        0x40a + 0x10 * (x)
    }

    #[doc(alias = "IO_SOUNDxLEN")]
    pub const fn io_soundxlen(x: u32) -> u32 {
        0x40c + 0x10 * (x)
    }

    pub const IO_SOUNDCNT: u32 = 0x500;

    pub const IO_SOUNDBIAS: u32 = 0x504;

    #[doc(alias = "IO_SNDCAPxCNT")]
    pub const fn io_sndcapxcnt(x: u32) -> u32 {
        0x508 + (x)
    }

    #[doc(alias = "IO_SNDCAPxDAD")]
    pub const fn io_sndcapxdad(x: u32) -> u32 {
        0x510 + 0x8 * (x)
    }

    #[doc(alias = "IO_SNDCAPxLEN")]
    pub const fn io_sndcapxlen(x: u32) -> u32 {
        0x514 + 0x8 * (x)
    }

    pub const IO_MITSUMI_WS0: u32 = 0x800000;

    pub const IO_MITSUMI_WS1: u32 = 0x808000;

    pub const IO_SCFG_JTAG: u32 = 0x4006;

    pub const IO_SCFG_MCINS: u32 = 0x4012;

    pub const IO_SCFG_MCREM: u32 = 0x4014;

    pub const IO_SCFG_WL: u32 = 0x4020;

    pub const IO_SCFG_OP: u32 = 0x4024;

    pub const IO_AES_CNT: u32 = 0x4400;

    pub const IO_AES_LEN: u32 = 0x4404;

    pub const IO_AES_WRFIFO: u32 = 0x4408;

    pub const IO_AES_RDFIFO: u32 = 0x440c;

    pub const IO_AES_IV: u32 = 0x4420;

    pub const IO_AES_MAC: u32 = 0x4430;

    #[doc(alias = "IO_AES_SLOTxKEY")]
    pub const fn io_aes_slotxkey(x: u32) -> u32 {
        0x4440 + 0x30 * (x)
    }

    #[doc(alias = "IO_AES_SLOTxX")]
    pub const fn io_aes_slotxx(x: u32) -> u32 {
        0x4450 + 0x30 * (x)
    }

    #[doc(alias = "IO_AES_SLOTxY")]
    pub const fn io_aes_slotxy(x: u32) -> u32 {
        0x4460 + 0x30 * (x)
    }

    pub const IO_I2C_DATA: u32 = 0x4500;

    pub const IO_I2C_CNT: u32 = 0x4501;

    pub const IO_MICEX_CNT: u32 = 0x4600;

    pub const IO_MICEX_DATA: u32 = 0x4604;

    pub const IO_SNDEXCNT: u32 = 0x4700;

    pub const IO_TMIO0_BASE: u32 = 0x4800;

    pub const IO_TMIO0_FIFO: u32 = 0x490c;

    pub const IO_TMIO1_BASE: u32 = 0x4a00;

    pub const IO_TMIO1_FIFO: u32 = 0x4b0c;

    /// lsb: data, msb: direction
    pub const IO_GPIO_CNT: u32 = 0x4c00;

    /// lsb: edge, msb: enable
    pub const IO_GPIO_IRQ: u32 = 0x4c02;

    /// lsb: /reset, msb: atheros/mitsumi switch
    pub const IO_GPIO_WL: u32 = 0x4c04;

    pub const IO_OTP_CID: u32 = 0x4d00;

    pub const IO_OTP_ERROR: u32 = 0x4d08;
}

/// Values that only apply to the ARM9.
pub mod arm9 {
    #[allow(unused_imports)]
    use super::*;

    pub const IO_GFX_A: u32 = 0x0000;

    pub const IO_GFX_B: u32 = 0x1000;

    pub const IO_DISPCNT: u32 = 0x000;

    #[doc(alias = "IO_BGxCNT")]
    pub const fn io_bgxcnt(x: u32) -> u32 {
        0x008 + 0x2 * (x)
    }

    #[doc(alias = "IO_BGxHOFS")]
    pub const fn io_bgxhofs(x: u32) -> u32 {
        0x010 + 0x4 * (x)
    }

    #[doc(alias = "IO_BGxVOFS")]
    pub const fn io_bgxvofs(x: u32) -> u32 {
        0x012 + 0x4 * (x)
    }

    #[doc(alias = "IO_BG2xPA")]
    pub const fn io_bg2xpa(x: u32) -> u32 {
        0x020 + 0x10 * (x)
    }

    #[doc(alias = "IO_BG2xPB")]
    pub const fn io_bg2xpb(x: u32) -> u32 {
        0x022 + 0x10 * (x)
    }

    #[doc(alias = "IO_BG2xPC")]
    pub const fn io_bg2xpc(x: u32) -> u32 {
        0x024 + 0x10 * (x)
    }

    #[doc(alias = "IO_BG2xPD")]
    pub const fn io_bg2xpd(x: u32) -> u32 {
        0x026 + 0x10 * (x)
    }

    #[doc(alias = "IO_BG2xX")]
    pub const fn io_bg2xx(x: u32) -> u32 {
        0x028 + 0x10 * (x)
    }

    #[doc(alias = "IO_BG2xY")]
    pub const fn io_bg2xy(x: u32) -> u32 {
        0x02c + 0x10 * (x)
    }

    #[doc(alias = "IO_WINxH")]
    pub const fn io_winxh(x: u32) -> u32 {
        0x040 + 0x2 * (x)
    }

    #[doc(alias = "IO_WINxV")]
    pub const fn io_winxv(x: u32) -> u32 {
        0x044 + 0x2 * (x)
    }

    pub const IO_WININ: u32 = 0x048;

    pub const IO_WINOUT: u32 = 0x04a;

    pub const IO_MOSAIC: u32 = 0x04c;

    pub const IO_BLDCNT: u32 = 0x050;

    pub const IO_BLDALPHA: u32 = 0x052;

    pub const IO_BLDY: u32 = 0x054;

    pub const IO_MASTER_BRIGHT: u32 = 0x06c;

    pub const IO_DISP3DCNT: u32 = 0x060;

    pub const IO_DISPCAPCNT: u32 = 0x064;

    pub const IO_DISP_MMEM_FIFO: u32 = 0x068;

    /// Actually usable on DS Lite with a special hardmod!
    pub const IO_TVOUTCNT: u32 = 0x070;

    #[doc(alias = "IO_DMAxFIL")]
    pub const fn io_dmaxfil(x: u32) -> u32 {
        0x0e0 + 0x4 * (x)
    }

    pub const IO_VRAMCNT_A: u32 = 0x240;

    pub const IO_VRAMCNT_B: u32 = 0x241;

    pub const IO_VRAMCNT_C: u32 = 0x242;

    pub const IO_VRAMCNT_D: u32 = 0x243;

    pub const IO_VRAMCNT_E: u32 = 0x244;

    pub const IO_VRAMCNT_F: u32 = 0x245;

    pub const IO_VRAMCNT_G: u32 = 0x246;

    pub const IO_WRAMCNT: u32 = 0x247;

    pub const IO_VRAMCNT_H: u32 = 0x248;

    pub const IO_VRAMCNT_I: u32 = 0x249;

    pub const IO_DIVCNT: u32 = 0x280;

    pub const IO_DIV_NUMER: u32 = 0x290;

    pub const IO_DIV_DENOM: u32 = 0x298;

    pub const IO_DIV_QUOT: u32 = 0x2a0;

    pub const IO_DIV_REM: u32 = 0x2a8;

    pub const IO_SQRTCNT: u32 = 0x2b0;

    pub const IO_SQRT_OUT: u32 = 0x2b4;

    pub const IO_SQRT_IN: u32 = 0x2b8;

    pub const IO_POSTFLG9: u32 = 0x300;

    pub const IO_POWCNT9: u32 = 0x304;

    pub const IO_SCFG_RST: u32 = 0x4006;
}
