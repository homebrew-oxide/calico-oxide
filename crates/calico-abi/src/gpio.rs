// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

pub const RCNT_SI: u32 = 1 << 2;

pub const RCNT_SI_DIR_OUT: u32 = 1 << 6;

pub const RCNT_SI_IRQ_ENABLE: u32 = 1 << 8;

/// Theoretical
pub const RCNT_MODE_SIO: u32 = 0 << 14;

pub const RCNT_MODE_GPIO: u32 = 2 << 14;

/// Theoretical
pub const RCNT_MODE_JOY: u32 = 3 << 14;

pub const RCNT_MODE_MASK: u32 = 3 << 14;

pub const RCNT_EXT_X: u32 = 1 << 0;

pub const RCNT_EXT_Y: u32 = 1 << 1;

pub const RCNT_EXT_DEBUG: u32 = 1 << 3;

pub const RCNT_EXT_PENIRQ: u32 = 1 << 6;

pub const RCNT_EXT_HINGE: u32 = 1 << 7;

pub const RCNT_RTC_SIO: u32 = 1 << 0;

pub const RCNT_RTC_SCK: u32 = 1 << 1;

pub const RCNT_RTC_CS: u32 = 1 << 2;

pub const RCNT_RTC_SIO_OUT: u32 = 1 << 4;

pub const RCNT_RTC_SCK_OUT: u32 = 1 << 5;

pub const RCNT_RTC_CS_OUT: u32 = 1 << 6;

pub const RCNT_RTC_SCK_0: u32 = RCNT_RTC_SCK_OUT;

pub const RCNT_RTC_SCK_1: u32 = RCNT_RTC_SCK_OUT | RCNT_RTC_SCK;

pub const RCNT_RTC_CS_0: u32 = RCNT_RTC_CS_OUT;

pub const RCNT_RTC_CS_1: u32 = RCNT_RTC_CS_OUT | RCNT_RTC_CS;

pub const GPIO_PIN_HEADPHONE_CONNECT: u32 = 5;

pub const GPIO_PIN_MCUIRQ: u32 = 6;

pub const GPIO_PIN_SOUND_ENABLE: u32 = 7;

#[doc(alias = "GPIO_CNT_PIN")]
pub const fn gpio_cnt_pin(x: u32) -> u32 {
    1 << (x)
}

#[doc(alias = "GPIO_CNT_DIR_OUT")]
pub const fn gpio_cnt_dir_out(x: u32) -> u32 {
    1 << (8 + (x))
}

#[doc(alias = "GPIO_IRQ_EDGE_RISING")]
pub const fn gpio_irq_edge_rising(x: u32) -> u32 {
    1 << (x)
}

#[doc(alias = "GPIO_IRQ_ENABLE")]
pub const fn gpio_irq_enable(x: u32) -> u32 {
    1 << (8 + (x))
}

/// Equivalent to 3DS 0x10147028
pub const GPIO_WL_ACTIVE: u32 = 1 << 0;

/// Equivalent to 3DS 0x10147014
pub const GPIO_WL_ATHEROS: u32 = 0 << 8;

pub const GPIO_WL_MITSUMI: u32 = 1 << 8;

pub const GPIO_WL_MASK: u32 = 1 << 8;

crate::c_enum! {
    pub enum GpioWlModule {
        Atheros = 0,
        Mitsumi = 1,
    }
}
