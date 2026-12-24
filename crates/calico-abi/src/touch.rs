// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Conversion and filtering of touch screen readings.

use crate::{
    env::TouchCalibration,
    lcd::{LCD_HEIGHT, LCD_WIDTH},
    tsc::{TouchPoint, TscResult},
};

/// Touch position in pixels and in raw 12-bit units.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
#[repr(C, align(4))]
pub struct TouchData {
    pub px: u16,
    pub py: u16,
    pub rawx: u16,
    pub rawy: u16,
}

#[derive(Clone, Copy, Default, Debug)]
struct Axis {
    scale: i32,
    offset: i32,
    max: i32,
}

impl Axis {
    /// Maps two raw values to two pixels, with 19 fractional bits.
    #[cold]
    fn new(raw: [u16; 2], lcd: [u8; 2], size: u32) -> Self {
        let [r1, r2] = raw.map(i32::from);
        let [l1, l2] = lcd.map(i32::from);
        // An unset calibration has no distance between the points. Everything maps to 0 then.
        let scale = ((l2 - l1) << 19).checked_div(r2 - r1).unwrap_or(0);
        let offset = (r1 + r2).wrapping_mul(scale).wrapping_sub((l1 + l2) << 19) / 2;
        Self { scale, offset, max: size as i32 - 1 }
    }

    fn pixel(&self, raw: u16) -> u16 {
        let value = i32::from(raw).wrapping_mul(self.scale);
        let pixel = value.wrapping_sub(self.offset).wrapping_add(self.scale / 2) >> 19;
        pixel.clamp(0, self.max) as u16
    }
}

/// Precomputed form of the calibration in the user settings.
#[derive(Clone, Copy, Default, Debug)]
pub struct Calibration {
    x: Axis,
    y: Axis,
}

impl Calibration {
    pub fn new(c: &TouchCalibration) -> Self {
        Self {
            x: Axis::new([c.raw_x1, c.raw_x2], [c.lcd_x1, c.lcd_x2], LCD_WIDTH),
            y: Axis::new([c.raw_y1, c.raw_y2], [c.lcd_y1, c.lcd_y2], LCD_HEIGHT),
        }
    }

    pub fn apply(&self, point: TouchPoint) -> TouchData {
        TouchData {
            px: self.x.pixel(point.x),
            py: self.y.pixel(point.y),
            rawx: point.x,
            rawy: point.y,
        }
    }
}

const MIN_THRESHOLD: u8 = 20;
const MAX_THRESHOLD: u8 = 35;
const HYSTERESIS: u16 = 4;

/// Adapts to the noise of the touch screen and replaces noisy readings with the last valid one.
#[derive(Clone, Copy, Debug)]
pub struct Filter {
    threshold: u8,
    valid: u16,
    noisy: u16,
    latch: Option<TouchPoint>,
}

impl Default for Filter {
    fn default() -> Self {
        Self::new()
    }
}

impl Filter {
    pub const fn new() -> Self {
        Self { threshold: MIN_THRESHOLD, valid: 0, noisy: 0, latch: None }
    }

    /// Largest difference between samples that the next reading should accept.
    pub const fn threshold(&self) -> u32 {
        self.threshold as u32
    }

    /// Takes a reading and the largest difference between its samples. Returns the position to
    /// report.
    pub fn update(
        &mut self,
        result: TscResult,
        point: TouchPoint,
        max_diff: u16,
    ) -> Option<TouchPoint> {
        self.adapt(result, max_diff);
        match result {
            TscResult::None => self.latch = None,
            TscResult::Noisy => {}
            TscResult::Valid => self.latch = Some(point),
        }
        self.latch
    }

    fn adapt(&mut self, result: TscResult, max_diff: u16) {
        match result {
            TscResult::None => {
                self.valid = 0;
                self.noisy = 0;
            }
            TscResult::Noisy => {
                self.valid = 0;
                self.noisy += 1;
                if self.noisy >= HYSTERESIS {
                    self.noisy = 0;
                    self.threshold = MAX_THRESHOLD.min(self.threshold + 1);
                }
            }
            TscResult::Valid => {
                self.noisy = 0;
                if max_diff >= u16::from(self.threshold / 2) {
                    self.valid = 0;
                    return;
                }
                self.valid += 1;
                if self.valid >= HYSTERESIS {
                    self.valid = 0;
                    if self.threshold > MIN_THRESHOLD {
                        self.threshold -= 1;
                        self.noisy = HYSTERESIS - 1;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CALIBRATION: TouchCalibration = TouchCalibration {
        raw_x1: 0x2a0,
        raw_y1: 0x320,
        lcd_x1: 32,
        lcd_y1: 32,
        raw_x2: 0xd80,
        raw_y2: 0xcf0,
        lcd_x2: 224,
        lcd_y2: 160,
    };

    #[test]
    fn calibration_maps_the_reference_points() {
        let c = Calibration::new(&CALIBRATION);
        let at = |x, y| {
            let t = c.apply(TouchPoint { x, y });
            (t.px, t.py)
        };
        assert_eq!(at(0x2a0, 0x320), (32, 32));
        assert_eq!(at(0xd80, 0xcf0), (224, 160));
        assert_eq!(at(0, 0), (0, 0));
        assert_eq!(at(0xfff, 0xfff), (255, 191));
    }

    #[test]
    fn missing_calibration_does_not_divide_by_zero() {
        let unset = TouchCalibration {
            raw_x2: 0x2a0,
            raw_y2: 0x320,
            lcd_x1: 0,
            lcd_y1: 0,
            lcd_x2: 0,
            lcd_y2: 0,
            ..CALIBRATION
        };
        let t = Calibration::new(&unset).apply(TouchPoint { x: 0x800, y: 0x800 });
        assert_eq!((t.px, t.py), (0, 0));
    }

    #[test]
    fn noise_raises_the_threshold_and_keeps_the_last_position() {
        let mut f = Filter::new();
        let p = TouchPoint { x: 1, y: 2 };
        let bad = TouchPoint { x: 9, y: 9 };
        assert_eq!(f.update(TscResult::Noisy, bad, 90), None);
        assert_eq!(f.update(TscResult::Valid, p, 0), Some(p));
        for _ in 0..4 {
            assert_eq!(f.update(TscResult::Noisy, bad, 90), Some(p));
        }
        assert_eq!(f.threshold(), 21);
        for _ in 0..4 {
            f.update(TscResult::Valid, p, 0);
        }
        assert_eq!(f.threshold(), 20);
        for _ in 0..100 {
            f.update(TscResult::Noisy, bad, 90);
        }
        assert_eq!(f.threshold(), 35);
        assert_eq!(f.update(TscResult::None, bad, 0), None);
        assert_eq!(f.update(TscResult::Noisy, bad, 0), None);
    }
}
