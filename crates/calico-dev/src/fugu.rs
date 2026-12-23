// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Blowfish, which protects the secure area of game cards.

pub const FUGU_NUM_ROUNDS: usize = 16;

/// Number of words in a [`Fugu`] state.
pub const FUGU_STATE_WORDS: usize = FUGU_NUM_ROUNDS + 2 + 4 * 256;

/// Cipher state. Messages are two words, the low one first.
#[doc(alias = "FuguState")]
#[derive(Clone, PartialEq, Eq, Debug)]
#[repr(C)]
pub struct Fugu {
    p: [u32; FUGU_NUM_ROUNDS + 2],
    s: [[u32; 256]; 4],
}

impl Fugu {
    /// Takes over a state: the round keys and then the four tables.
    pub fn from_words(words: &[u32; FUGU_STATE_WORDS]) -> Self {
        let (p, s) = words.split_at(FUGU_NUM_ROUNDS + 2);
        Self {
            p: core::array::from_fn(|i| p[i]),
            s: core::array::from_fn(|i| core::array::from_fn(|j| s[i * 256 + j])),
        }
    }

    fn round(&self, x: u32) -> u32 {
        let [a, b, c, d] = x.to_be_bytes().map(usize::from);
        let h = self.s[0][a].wrapping_add(self.s[1][b]);
        (h ^ self.s[2][c]).wrapping_add(self.s[3][d])
    }

    /// Mixes a key into the state. Its bytes count in memory order.
    ///
    /// # Panics
    ///
    /// Panics if the key is empty.
    #[doc(alias = "fuguKeySchedule")]
    pub fn key_schedule(&mut self, key: &[u32]) {
        assert!(!key.is_empty());
        for (p, k) in self.p.iter_mut().zip(key.iter().cycle()) {
            *p ^= k.swap_bytes();
        }
        let mut pad = [0; 2];
        for i in (0..self.p.len()).step_by(2) {
            self.encrypt(&mut pad);
            [self.p[i + 1], self.p[i]] = pad;
        }
        for table in 0..4 {
            for i in (0..256).step_by(2) {
                self.encrypt(&mut pad);
                [self.s[table][i + 1], self.s[table][i]] = pad;
            }
        }
    }

    #[doc(alias = "fuguEncrypt")]
    pub fn encrypt(&self, block: &mut [u32; 2]) {
        let [mut r, mut l] = *block;
        for p in &self.p[..FUGU_NUM_ROUNDS] {
            l ^= p;
            r ^= self.round(l);
            (l, r) = (r, l);
        }
        *block = [l ^ self.p[FUGU_NUM_ROUNDS], r ^ self.p[FUGU_NUM_ROUNDS + 1]];
    }

    #[doc(alias = "fuguDecrypt")]
    pub fn decrypt(&self, block: &mut [u32; 2]) {
        let [mut r, mut l] = *block;
        for p in self.p[2..].iter().rev() {
            l ^= p;
            r ^= self.round(l);
            (l, r) = (r, l);
        }
        *block = [l ^ self.p[1], r ^ self.p[0]];
    }
}

/// Cipher with the key that game cards derive from their game code.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FuguNtr {
    pub state: Fugu,
    key: [u32; 3],
}

impl FuguNtr {
    /// `initial_state` comes from the BIOS of the console.
    #[doc(alias = "fuguNtrInit")]
    pub fn new(initial_state: Fugu, key: u32) -> Self {
        Self { state: initial_state, key: [key, key >> 1, key << 1] }
    }

    /// Runs one level of the key schedule.
    #[doc(alias = "fuguNtrKeySchedule")]
    pub fn key_schedule(&mut self, full_key: bool, tweak: bool) {
        let [k0, k1, k2] = &mut self.key;
        if tweak {
            *k1 <<= 1;
            *k2 >>= 1;
        }
        let mut high = [*k1, *k2];
        self.state.encrypt(&mut high);
        let mut low = [*k0, high[0]];
        self.state.encrypt(&mut low);
        self.key = [low[0], low[1], high[1]];
        self.state.key_schedule(&self.key[..if full_key { 3 } else { 2 }]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    /// The initial state of Blowfish: the fraction of pi, from Machin's formula.
    fn pi() -> Fugu {
        const LEN: usize = FUGU_STATE_WORDS + 3;
        fn div(x: &mut [u32], d: u64) {
            x.iter_mut().fold(0, |rem, w| {
                let v = rem << 32 | u64::from(*w);
                *w = (v / d) as u32;
                v % d
            });
        }
        // sum += sign * scale * atan(1 / n)
        fn atan(sum: &mut [i64], scale: u32, n: u64, mut sign: i64) {
            let mut power = [0; LEN];
            power[0] = scale;
            div(&mut power, n);
            for k in (1..).step_by(2) {
                if power.iter().all(|w| *w == 0) {
                    break;
                }
                let mut term = power;
                div(&mut term, k);
                sum.iter_mut().zip(term).for_each(|(s, t)| *s += sign * i64::from(t));
                sign = -sign;
                div(&mut power, n * n);
            }
        }
        let mut sum = [0; LEN];
        atan(&mut sum, 16, 5, 1);
        atan(&mut sum, 4, 239, -1);
        let mut carry = 0;
        let mut words: Vec<u32> = Vec::new();
        for s in sum.iter().rev() {
            let v = s + carry;
            words.push(v as u32);
            carry = v >> 32;
        }
        words.reverse();
        assert_eq!(words[0], 3);
        Fugu::from_words(words[1..][..FUGU_STATE_WORDS].try_into().unwrap())
    }

    #[test]
    fn published_vectors() {
        let initial = pi();
        assert_eq!((initial.p[0], initial.s[0][0]), (0x243f_6a88, 0xd131_0ba6));
        // Eric Young's vectors: key, plain text, cipher text.
        let vectors: [(u64, u64, u64); 5] = [
            (0, 0, 0x4ef9_9745_6198_dd78),
            (u64::MAX, u64::MAX, 0x5186_6fd5_b85e_cb8a),
            (0x0123_4567_89ab_cdef, 0x1111_1111_1111_1111, 0x61f9_c380_2281_b096),
            (0xfedc_ba98_7654_3210, 0x0123_4567_89ab_cdef, 0x0ace_ab0f_c6a0_a28d),
            (0x7ca1_1045_4a1a_6e57, 0x01a1_d6d0_3977_6742, 0x59c6_8245_eb05_282b),
        ];
        for (key, plain, cipher) in vectors {
            let mut fugu = initial.clone();
            fugu.key_schedule(&[((key >> 32) as u32).swap_bytes(), (key as u32).swap_bytes()]);
            let mut block = [plain as u32, (plain >> 32) as u32];
            fugu.encrypt(&mut block);
            assert_eq!(block, [cipher as u32, (cipher >> 32) as u32]);
            fugu.decrypt(&mut block);
            assert_eq!(block, [plain as u32, (plain >> 32) as u32]);
        }
    }
}
