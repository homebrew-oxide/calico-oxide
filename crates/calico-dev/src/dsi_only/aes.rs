// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! AES in software, for the few blocks that the WPA handshake needs.

pub const BLOCK_LEN: usize = 16;
const MAX_ROUNDS: usize = 14;

const fn double(x: u8) -> u8 {
    (x << 1) ^ ((x >> 7) * 0x1b)
}

const SBOX: [u8; 256] = {
    let mut sbox = [0; 256];
    sbox[0] = 0x63;
    // `p` runs through all values as powers of 3, and `q` is always its inverse.
    let (mut p, mut q) = (1_u8, 1_u8);
    loop {
        p ^= double(p);
        q ^= q << 1;
        q ^= q << 2;
        q ^= q << 4;
        q ^= (q >> 7) * 0x09;
        sbox[p as usize] =
            0x63 ^ q ^ q.rotate_left(1) ^ q.rotate_left(2) ^ q.rotate_left(3) ^ q.rotate_left(4);
        if p == 1 {
            break sbox;
        }
    }
};

static INV_SBOX: [u8; 256] = {
    let mut inverse = [0; 256];
    let mut i = 0;
    while i < 256 {
        inverse[SBOX[i] as usize] = i as u8;
        i += 1;
    }
    inverse
};

static FORWARD_SBOX: [u8; 256] = SBOX;

fn sub(x: u8) -> u8 {
    FORWARD_SBOX[usize::from(x)]
}

type Block = [u8; BLOCK_LEN];

fn mix_columns(block: &mut Block) {
    for column in block.as_chunks_mut::<4>().0 {
        let [a, b, c, d] = *column;
        let all = a ^ b ^ c ^ d;
        *column = [
            a ^ all ^ double(a ^ b),
            b ^ all ^ double(b ^ c),
            c ^ all ^ double(c ^ d),
            d ^ all ^ double(d ^ a),
        ];
    }
}

fn inv_mix_columns(block: &mut Block) {
    // The inverse matrix is the forward one times this.
    for [a, b, c, d] in block.as_chunks_mut::<4>().0 {
        let u = double(double(*a ^ *c));
        let v = double(double(*b ^ *d));
        *a ^= u;
        *b ^= v;
        *c ^= u;
        *d ^= v;
    }
    mix_columns(block);
}

/// Expanded key.
#[doc(alias = "WpaAesContext")]
#[derive(Clone, Debug)]
pub struct Aes {
    round_keys: [Block; MAX_ROUNDS + 1],
    rounds: usize,
}

impl Aes {
    /// Expands a key of 16, 24 or 32 bytes.
    #[doc(alias("wpaAesSetEncryptKey", "wpaAesSetDecryptKey"))]
    pub fn new(key: &[u8]) -> Option<Self> {
        if !matches!(key.len(), 16 | 24 | 32) {
            return None;
        }
        let key_words = key.len() / 4;
        let rounds = key_words + 6;
        let mut round_keys = [[0; BLOCK_LEN]; MAX_ROUNDS + 1];
        let (words, _) = round_keys.as_flattened_mut().as_chunks_mut::<4>();
        words.as_flattened_mut()[..key.len()].copy_from_slice(key);
        let mut round_constant = 1;
        for i in key_words..4 * (rounds + 1) {
            let mut word = words[i - 1];
            if i % key_words == 0 {
                word.rotate_left(1);
                word = word.map(sub);
                word[0] ^= round_constant;
                round_constant = double(round_constant);
            } else if key_words > 6 && i % key_words == 4 {
                word = word.map(sub);
            }
            for (byte, old) in word.iter_mut().zip(words[i - key_words]) {
                *byte ^= old;
            }
            words[i] = word;
        }
        Some(Self { round_keys, rounds })
    }

    fn add_round_key(&self, block: &mut Block, round: usize) {
        for (byte, key) in block.iter_mut().zip(&self.round_keys[round]) {
            *byte ^= key;
        }
    }

    #[doc(alias = "wpaAesEncrypt")]
    pub fn encrypt(&self, block: &mut Block) {
        self.add_round_key(block, 0);
        for round in 1..=self.rounds {
            // Substitutes the bytes and shifts row `n` to the left by `n`.
            *block = core::array::from_fn(|i| sub(block[(i + 4 * (i % 4)) % BLOCK_LEN]));
            if round != self.rounds {
                mix_columns(block);
            }
            self.add_round_key(block, round);
        }
    }

    #[doc(alias = "wpaAesDecrypt")]
    pub fn decrypt(&self, block: &mut Block) {
        for round in (1..=self.rounds).rev() {
            self.add_round_key(block, round);
            if round != self.rounds {
                inv_mix_columns(block);
            }
            *block = core::array::from_fn(|i| {
                INV_SBOX[usize::from(block[(i + 12 * (i % 4)) % BLOCK_LEN])]
            });
        }
        self.add_round_key(block, 0);
    }
}

/// Size of the units that [`unwrap_key`] works on.
#[doc(alias = "WPA_AES_WRAP_BLK_LEN")]
pub const WRAP_BLOCK_LEN: usize = 8;

/// Undoes the AES key wrap of RFC 3394 in place. Returns the part with the plaintext, or `None` if
/// the data is damaged or `kek` is wrong.
#[doc(alias = "wpaAesUnwrap")]
pub fn unwrap_key<'a>(kek: &[u8], data: &'a mut [u8]) -> Option<&'a mut [u8]> {
    let aes = Aes::new(kek)?;
    let (head, out) = data.split_first_chunk_mut::<WRAP_BLOCK_LEN>()?;
    let mut a = u64::from_be_bytes(*head);
    let (blocks, _) = out.as_chunks_mut::<WRAP_BLOCK_LEN>();
    let count = blocks.len();
    for j in (0..6).rev() {
        for (i, r) in blocks.iter_mut().enumerate().rev() {
            let counter = (count * j + i + 1) as u64;
            let mut block = [0; BLOCK_LEN];
            block[..8].copy_from_slice(&(a ^ counter).to_be_bytes());
            block[8..].copy_from_slice(r);
            aes.decrypt(&mut block);
            let [high, low] = *block.as_chunks::<WRAP_BLOCK_LEN>().0 else { unreachable!() };
            a = u64::from_be_bytes(high);
            *r = low;
        }
    }
    (a == 0xa6a6_a6a6_a6a6_a6a6).then_some(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::vec::Vec;

    /// The opposite of [`unwrap_key`], as RFC 3394 describes it.
    pub fn wrap_key(kek: &[u8], plain: &[u8]) -> Vec<u8> {
        let aes = Aes::new(kek).unwrap();
        let mut a = [0xa6; 8];
        let mut blocks: Vec<[u8; 8]> = plain.as_chunks().0.to_vec();
        let count = blocks.len();
        for j in 0..6 {
            for (i, r) in blocks.iter_mut().enumerate() {
                let mut block = [0; 16];
                block[..8].copy_from_slice(&a);
                block[8..].copy_from_slice(r);
                aes.encrypt(&mut block);
                let counter = ((count * j + i + 1) as u64).to_be_bytes();
                a = core::array::from_fn(|n| block[n] ^ counter[n]);
                r.copy_from_slice(&block[8..]);
            }
        }
        [&a[..], blocks.as_flattened()].concat()
    }

    fn counting<const N: usize>() -> [u8; N] {
        core::array::from_fn(|i| i as u8)
    }

    /// From the appendix of FIPS 197.
    #[test]
    fn fips_197_vectors() {
        let plain: Block = core::array::from_fn(|i| i as u8 * 0x11);
        let cases: [(&[u8], u128); 3] = [
            (&counting::<16>(), 0x69c4e0d8_6a7b0430_d8cdb780_70b4c55a),
            (&counting::<24>(), 0xdda97ca4_864cdfe0_6eaf70a0_ec0d7191),
            (&counting::<32>(), 0x8ea2b7ca_516745bf_eafc4990_4b496089),
        ];
        for (key, expected) in cases {
            let aes = Aes::new(key).unwrap();
            let mut block = plain;
            aes.encrypt(&mut block);
            assert_eq!(u128::from_be_bytes(block), expected);
            aes.decrypt(&mut block);
            assert_eq!(block, plain);
        }
        assert!(Aes::new(&[0; 17]).is_none());
    }

    /// From RFC 3394.
    #[test]
    fn key_wrap() {
        let kek = counting::<16>();
        let plain: Block = core::array::from_fn(|i| i as u8 * 0x11);
        let mut wrapped = wrap_key(&kek, &plain);
        assert_eq!(wrapped[..8], 0x1fa68b0a_8112b447_u64.to_be_bytes());
        assert_eq!(wrapped[16..], 0x9d3e8623_71d2cfe5_u64.to_be_bytes());
        let mut damaged = wrapped.clone();
        damaged[9] ^= 1;
        assert_eq!(unwrap_key(&kek, &mut damaged), None);
        assert_eq!(unwrap_key(&kek, &mut wrapped).as_deref(), Some(&plain[..]));
        assert_eq!(unwrap_key(&kek, &mut [0; 7]), None);
    }
}
