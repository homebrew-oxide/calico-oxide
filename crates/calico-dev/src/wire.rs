// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Structures in packets and commands. All of them are little-endian and have no padding.

/// Value with a fixed encoding.
pub trait Wire: Sized {
    const SIZE: usize;

    /// Decodes the first [`Self::SIZE`] bytes.
    fn decode(bytes: &[u8]) -> Self;

    /// Encodes the value to the first [`Self::SIZE`] bytes.
    fn encode(&self, out: &mut [u8]);

    /// Like [`Self::decode`], but returns `None` if there are not enough bytes.
    fn read(bytes: &[u8]) -> Option<Self> {
        (bytes.len() >= Self::SIZE).then(|| Self::decode(bytes))
    }
}

macro_rules! integers {
    ($($ty:ty)*) => {$(
        impl Wire for $ty {
            const SIZE: usize = size_of::<$ty>();

            fn decode(bytes: &[u8]) -> Self {
                let mut value = [0; Self::SIZE];
                value.copy_from_slice(&bytes[..Self::SIZE]);
                Self::from_le_bytes(value)
            }

            fn encode(&self, out: &mut [u8]) {
                out[..Self::SIZE].copy_from_slice(&self.to_le_bytes());
            }
        }
    )*};
}
integers!(u8 i8 u16 i16 u32);

/// Integer in network byte order.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Be16(pub u16);

impl Wire for Be16 {
    const SIZE: usize = 2;

    fn decode(bytes: &[u8]) -> Self {
        Self(u16::decode(bytes).swap_bytes())
    }

    fn encode(&self, out: &mut [u8]) {
        self.0.swap_bytes().encode(out);
    }
}

impl<const N: usize> Wire for [u8; N] {
    const SIZE: usize = N;

    fn decode(bytes: &[u8]) -> Self {
        let mut value = [0; N];
        value.copy_from_slice(&bytes[..N]);
        value
    }

    fn encode(&self, out: &mut [u8]) {
        out[..N].copy_from_slice(self);
    }
}

/// Defines a structure of [`Wire`] values. The number is its size.
macro_rules! wire {
    ($($(#[$meta:meta])* pub struct $name:ident = $size:literal {
        $($(#[$field_meta:meta])* pub $field:ident: $ty:ty,)*
    })*) => {$(
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
        pub struct $name {
            $($(#[$field_meta])* pub $field: $ty,)*
        }

        const _: () = assert!(<$name as $crate::wire::Wire>::SIZE == $size);

        impl $crate::wire::Wire for $name {
            const SIZE: usize = 0 $(+ <$ty as $crate::wire::Wire>::SIZE)*;

            #[allow(unused_assignments)]
            fn decode(bytes: &[u8]) -> Self {
                let mut pos = 0;
                $(
                    let $field = <$ty as $crate::wire::Wire>::decode(&bytes[pos..]);
                    pos += <$ty as $crate::wire::Wire>::SIZE;
                )*
                Self { $($field,)* }
            }

            #[allow(unused_assignments)]
            fn encode(&self, out: &mut [u8]) {
                let mut pos = 0;
                $(
                    $crate::wire::Wire::encode(&self.$field, &mut out[pos..]);
                    pos += <$ty as $crate::wire::Wire>::SIZE;
                )*
            }
        }
    )*};
}
pub(crate) use wire;

#[cfg(test)]
mod tests {
    use super::*;

    wire! {
        pub struct Sample = 9 {
            pub a: u8,
            pub b: Be16,
            pub c: u32,
            pub d: [u8; 2],
        }
    }

    #[test]
    fn round_trip() {
        let bytes = [1, 2, 3, 4, 5, 6, 7, 8, 9];
        let sample = Sample::read(&bytes).unwrap();
        assert_eq!(sample, Sample { a: 1, b: Be16(0x203), c: 0x706_0504, d: [8, 9] });
        let mut out = [0; 9];
        sample.encode(&mut out);
        assert_eq!(out, bytes);
        assert_eq!(Sample::read(&bytes[..8]), None);
    }
}
