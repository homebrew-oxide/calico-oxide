// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! SHA-1 and its use as a message authentication code.

/// Size of a digest.
#[doc(alias = "WPA_SHA1_LEN")]
pub const DIGEST_LEN: usize = 20;
const BLOCK_LEN: usize = 64;

/// SHA-1 of data that arrives in parts.
#[derive(Clone, Debug)]
pub struct Sha1 {
    state: [u32; 5],
    block: [u8; BLOCK_LEN],
    len: u64,
}

impl Default for Sha1 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha1 {
    pub const fn new() -> Self {
        Self {
            state: [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476, 0xc3d2_e1f0],
            block: [0; BLOCK_LEN],
            len: 0,
        }
    }

    fn process_block(&mut self) {
        let (words, _) = self.block.as_chunks::<4>();
        let mut w = [0; 16];
        for (out, bytes) in w.iter_mut().zip(words) {
            *out = u32::from_be_bytes(*bytes);
        }
        let [mut a, mut b, mut c, mut d, mut e] = self.state;
        for i in 0..80 {
            if i >= 16 {
                let mixed = w[(i + 13) % 16] ^ w[(i + 8) % 16] ^ w[(i + 2) % 16] ^ w[i % 16];
                w[i % 16] = mixed.rotate_left(1);
            }
            let (f, k) = match i {
                0..20 => (b & c | !b & d, 0x5a82_7999),
                20..40 => (b ^ c ^ d, 0x6ed9_eba1),
                40..60 => (b & c | b & d | c & d, 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6_u32),
            };
            let next = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(w[i % 16]);
            (a, b, c, d, e) = (next, a, b.rotate_left(30), c, d);
        }
        for (state, value) in self.state.iter_mut().zip([a, b, c, d, e]) {
            *state = state.wrapping_add(value);
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        while !data.is_empty() {
            let used = (self.len % BLOCK_LEN as u64) as usize;
            let (now, rest) = data.split_at(data.len().min(BLOCK_LEN - used));
            self.block[used..used + now.len()].copy_from_slice(now);
            self.len += now.len() as u64;
            if used + now.len() == BLOCK_LEN {
                self.process_block();
            }
            data = rest;
        }
    }

    pub fn finish(mut self) -> [u8; DIGEST_LEN] {
        let bits = self.len * 8;
        self.update(&[0x80]);
        while self.len % BLOCK_LEN as u64 != 56 {
            self.update(&[0]);
        }
        self.update(&bits.to_be_bytes());
        let mut digest = [0; DIGEST_LEN];
        for (out, word) in digest.as_chunks_mut::<4>().0.iter_mut().zip(self.state) {
            *out = word.to_be_bytes();
        }
        digest
    }

    pub fn digest(data: &[u8]) -> [u8; DIGEST_LEN] {
        let mut hash = Self::new();
        hash.update(data);
        hash.finish()
    }
}

/// HMAC-SHA1 of the concatenation of all `parts`.
#[doc(alias = "wpaHmacSha1")]
pub fn hmac_sha1(key: &[u8], parts: &[&[u8]]) -> [u8; DIGEST_LEN] {
    let mut block = [0; BLOCK_LEN];
    if key.len() > BLOCK_LEN {
        block[..DIGEST_LEN].copy_from_slice(&Sha1::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha1::new();
    inner.update(&block.map(|b| b ^ 0x36));
    parts.iter().for_each(|part| inner.update(part));
    let mut outer = Sha1::new();
    outer.update(&block.map(|b| b ^ 0x5c));
    outer.update(&inner.finish());
    outer.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fips_180_vectors() {
        let abc = [
            0xa9, 0x99, 0x3e, 0x36, 0x47, 0x06, 0x81, 0x6a, 0xba, 0x3e, 0x25, 0x71, 0x78, 0x50,
            0xc2, 0x6c, 0x9c, 0xd0, 0xd8, 0x9d,
        ];
        assert_eq!(Sha1::digest(b"abc"), abc);
        let digest = Sha1::digest(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq");
        assert_eq!(digest[..4], [0x84, 0x98, 0x3e, 0x44]);
        assert_eq!(digest[16..], [0xe5, 0x46, 0x70, 0xf1]);
        assert_eq!(Sha1::digest(b"")[..4], [0xda, 0x39, 0xa3, 0xee]);
    }

    #[test]
    fn parts_do_not_matter() {
        let data: std::vec::Vec<u8> = (0..200).collect();
        let mut hash = Sha1::new();
        data.chunks(37).for_each(|part| hash.update(part));
        assert_eq!(hash.finish(), Sha1::digest(&data));
    }

    /// From RFC 2202.
    #[test]
    fn hmac_vectors() {
        let mac = hmac_sha1(b"Jefe", &[b"what do ya want ", b"for nothing?"]);
        assert_eq!(mac[..8], [0xef, 0xfc, 0xdf, 0x6a, 0xe5, 0xeb, 0x2f, 0xa2]);
        assert_eq!(mac[16..], [0x25, 0x9a, 0x7c, 0x79]);
        let mac =
            hmac_sha1(&[0xaa; 80], &[b"Test Using Larger Than Block-Size Key - Hash Key First"]);
        assert_eq!(mac[..8], [0xaa, 0x4a, 0xe5, 0xe1, 0x52, 0x72, 0xd0, 0x0e]);
        assert_eq!(mac[16..], [0xed, 0x40, 0x21, 0x12]);
    }
}
