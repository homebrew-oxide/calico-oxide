// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro

crate::c_enum! {
    pub enum TscPowerMode {
        Auto = 0,
        AdcOn = 1,
        RefOn = 2,
        AllOn = 3,
    }
}

crate::c_enum! {
    pub enum TscRef {
        Differential = 0,
        SingleEnded = 4,
    }
}

crate::c_enum! {
    pub enum TscConvMode {
        Bits12 = 0,
        Bits8 = 8,
    }
}

crate::c_enum! {
    pub enum TscChannel {
        T0 = 4,
        Y = 0x10,
        VBAT = 0x24,
        Z1 = 0x30,
        Z2 = 0x40,
        X = 0x50,
        AUX = 0x64,
        T1 = 0x74,
    }
}

crate::c_enum! {
    pub enum TscResult {
        None = 0,
        Noisy = 1,
        Valid = 2,
    }
}

/// Command byte that starts a conversion.
#[doc(alias = "tscMakeCmd")]
pub const fn tsc_make_cmd(ch: TscChannel, conv: TscConvMode, power: TscPowerMode) -> u8 {
    (power as u32 | conv as u32 | ch as u32 | 1 << 7) as u8
}

/// Averaged touch position in raw units.
#[doc(alias = "TscTouchData")]
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
#[repr(C, align(4))]
pub struct TouchPoint {
    pub x: u16,
    pub y: u16,
}

/// Largest difference between any two samples.
pub fn max_difference(samples: &[u16; 5]) -> u16 {
    let max = samples.iter().max().unwrap_or(&0);
    let min = samples.iter().min().unwrap_or(&0);
    max - min
}

/// Reduces five samples of one axis to a value. It is valid when three of them are closer
/// together than `threshold`.
pub fn pick_sample(samples: &[u16; 5], threshold: u32) -> (u16, TscResult) {
    for i in 0..3 {
        let close = |&&s: &&u16| u32::from(s.abs_diff(samples[i])) < threshold;
        let mut others = samples[i + 1..].iter().filter(close);
        if let (Some(&a), Some(&b)) = (others.next(), others.next()) {
            // Weights the reference twice, which avoids a division by 3.
            let sum = 2 * u32::from(samples[i]) + u32::from(a) + u32::from(b);
            return ((sum / 4) as u16, TscResult::Valid);
        }
    }
    (((u32::from(samples[0]) + u32::from(samples[4])) / 2) as u16, TscResult::Noisy)
}

/// Reduces five positions to one. It is valid when two others are close to one of the first four.
pub fn pick_point(xs: &[u16; 5], ys: &[u16; 5], threshold: u32) -> (TouchPoint, TscResult) {
    let mut point = TouchPoint::default();
    for i in 0..4 {
        let (mut x, mut y, mut count) = (0u32, 0u32, 0u32);
        for j in 0..5 {
            let near = |v: &[u16; 5]| u32::from(v[i].abs_diff(v[j])) < threshold;
            if i == j || (near(xs) && near(ys)) {
                x += u32::from(xs[j]);
                y += u32::from(ys[j]);
                count += 1;
            }
        }
        point = TouchPoint { x: (x / count) as u16, y: (y / count) as u16 };
        if count >= 3 {
            return (point, TscResult::Valid);
        }
    }
    (point, TscResult::Noisy)
}

/// Decodes the ten big-endian values that the DSi codec returns. `None` means that the pen was
/// lifted.
pub fn decode_codec_samples(raw: &[u8; 20]) -> Option<([u16; 5], [u16; 5])> {
    let mut values = [0u16; 10];
    for (value, bytes) in values.iter_mut().zip(raw.as_chunks::<2>().0) {
        *value = u16::from_be_bytes(*bytes);
    }
    if values.iter().any(|v| v & 0xf000 != 0) {
        return None;
    }
    let [x0, x1, x2, x3, x4, y0, y1, y2, y3, y4] = values;
    Some(([x0, x1, x2, x3, x4], [y0, y1, y2, y3, y4]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands() {
        use {TscChannel::*, TscConvMode::*, TscPowerMode::*};
        assert_eq!(tsc_make_cmd(X, Bits12, AdcOn), 0xd1);
        assert_eq!(tsc_make_cmd(Y, Bits12, AdcOn), 0x91);
        assert_eq!(tsc_make_cmd(T0, Bits12, Auto), 0x84);
        assert_eq!(tsc_make_cmd(AUX, Bits8, Auto), 0xec);
    }

    #[test]
    fn a_sample_needs_two_close_neighbors() {
        assert_eq!(pick_sample(&[100, 102, 104, 900, 0], 20), (101, TscResult::Valid));
        assert_eq!(pick_sample(&[900, 100, 0, 104, 108], 20), (103, TscResult::Valid));
        assert_eq!(pick_sample(&[0, 100, 200, 300, 400], 20), (200, TscResult::Noisy));
        assert_eq!(pick_sample(&[0, 20, 20, 60, 90], 20), (45, TscResult::Noisy));
        assert_eq!(max_difference(&[7, 3, 9, 5, 4]), 6);
    }

    #[test]
    fn a_point_needs_both_axes_to_agree() {
        let xs = [100, 101, 102, 103, 900];
        assert_eq!(
            pick_point(&xs, &[50, 50, 50, 50, 50], 20),
            (TouchPoint { x: 101, y: 50 }, TscResult::Valid)
        );
        let (_, result) = pick_point(&xs, &[0, 100, 200, 300, 400], 20);
        assert_eq!(result, TscResult::Noisy);
    }

    #[test]
    fn codec_samples_flag_a_lifted_pen() {
        let mut raw = [0u8; 20];
        raw[..4].copy_from_slice(&[0x01, 0x23, 0x0f, 0xff]);
        raw[18..].copy_from_slice(&[0x04, 0x56]);
        let (xs, ys) = decode_codec_samples(&raw).unwrap();
        assert_eq!((xs, ys), ([0x123, 0xfff, 0, 0, 0], [0, 0, 0, 0, 0x456]));
        raw[10] = 0x10;
        assert_eq!(decode_codec_samples(&raw), None);
    }
}
