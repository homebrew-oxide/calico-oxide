// SPDX-License-Identifier: ZPL-2.1
//! Calls of the BIOS.

use crate::check;
use calico::{
    abi::{gba::bios::*, irq::IRQ_VBLANK},
    bios::{self, BitUnpackParams},
    irq, lcd,
    mm::MM_PALRAM,
};
use core::{ffi::c_void, hint::black_box, num::NonZeroI32};

#[repr(C, align(4))]
struct Aligned<const N: usize>([u8; N]);

/// Decompresses `data` with `f` into a buffer and compares the start with `expected`.
fn unpack(name: &str, f: unsafe fn(*const c_void, *mut c_void), data: &[u8], expected: &[u8]) {
    let mut source = Aligned([0; 32]);
    source.0[..data.len()].copy_from_slice(data);
    let mut out = Aligned([0; 32]);
    // SAFETY: the data is complete and the result fits into the buffer.
    unsafe { f(black_box(&source).0.as_ptr().cast(), out.0.as_mut_ptr().cast()) };
    let out = &black_box(&out).0[..expected.len()];
    check(name, out == expected, format_args!("{}", str::from_utf8(out).unwrap_or("?")));
}

fn check_math() {
    let den = |n| NonZeroI32::new(black_box(n)).unwrap();
    let div = bios::div_mod(black_box(-7), den(2));
    let big = bios::div_mod(black_box(i32::MAX), den(-3));
    check(
        "svc div",
        (div.quot, div.rem) == (-3, -1) && (big.quot, big.rem) == (-715_827_882, 1),
        format_args!("{div:?}"),
    );
    let roots = [0, 99, 1 << 30, u32::MAX].map(|n| bios::sqrt(black_box(n)));
    check("svc sqrt", roots == [0, 9, 32768, 65535], format_args!("{roots:?}"));
    let angle = bios::arc_tan(black_box(1 << 14));
    check("svc arctan", angle.abs_diff(0x2000) <= 2, format_args!("{angle:#x}"));
    let angles = [(100, 0), (0, 100), (-100, 0), (0, -100), (100, 100)]
        .map(|(x, y)| bios::arc_tan2(black_box(x), y));
    check(
        "svc arctan2",
        angles[..4] == [0, 0x4000, 0x8000, 0xc000] && angles[4].abs_diff(0x2000) <= 2,
        format_args!("{angles:x?}"),
    );
}

fn check_memory() {
    let source: [u32; 16] = core::array::from_fn(|i| 0x0101_0101 * i as u32);
    let source = black_box(&source);
    let mut out = [0u32; 16];
    let set = |src: *const u32, dst: *mut u32, mode| {
        // SAFETY: every caller stays inside the two arrays.
        unsafe { bios::cpu_set(src.cast(), dst.cast(), mode) };
    };
    set(source.as_ptr(), out.as_mut_ptr(), svc_set_size_32(64) | SVC_SET_UNIT_32);
    let words = black_box(&out) == source;
    set(source[3..].as_ptr(), out.as_mut_ptr(), svc_set_size_16(8) | SVC_SET_FIXED);
    let halves = black_box(&out)[..3] == [0x0303_0303, 0x0303_0303, 0x0202_0202];
    check("svc cpuset", words && halves, format_args!("copy {words}, fill {halves}"));

    let mut out = [0u32; 17];
    // SAFETY: 8 words are one block, and both arrays hold it.
    unsafe {
        bios::cpu_fast_set(source.as_ptr().cast(), out.as_mut_ptr().cast(), svc_set_size_32(32));
    }
    let out = black_box(&out);
    let copy = out[..8] == source[..8] && out[8] == 0;
    check("svc cpufastset", copy, format_args!("{:x?}", &out[6..9]));

    let params =
        BitUnpackParams { in_length_bytes: 1, in_width_bits: 1, out_width_bits: 8, data_offset: 4 };
    let mut out = [0u32; 2];
    let bits = Aligned([0b1010_0001]);
    // SAFETY: one byte becomes 8 bytes.
    unsafe { bios::bit_unpack(bits.0.as_ptr().cast(), out.as_mut_ptr().cast(), &params) };
    check("svc bitunpack", black_box(out) == [0x0000_0005, 0x0500_0500], format_args!("{out:x?}"));
}

fn check_compression() {
    // "AB" as it is, then 6 bytes from 2 bytes back.
    let lz77 = [0x10, 8, 0, 0, 0x20, b'A', b'B', 0x30, 1];
    unpack("svc lz77 wram", bios::lz77_uncomp_wram, &lz77, b"ABABABAB");
    unpack("svc lz77 vram", bios::lz77_uncomp_vram, &lz77, b"ABABABAB");
    // 4 times "x", then "yz".
    let rl = [0x30, 6, 0, 0, 0x81, b'x', 0x01, b'y', b'z'];
    unpack("svc rle wram", bios::rl_uncomp_wram, &rl, b"xxxxyz");
    unpack("svc rle vram", bios::rl_uncomp_vram, &rl, b"xxxxyz");
    let diff8 = [0x81, 4, 0, 0, b'a', 1, 1, 1];
    unpack("svc diff8 wram", bios::diff8_unfilter_wram, &diff8, b"abcd");
    unpack("svc diff8 vram", bios::diff8_unfilter_vram, &diff8, b"abcd");
    let diff16 = [0x82, 4, 0, 0, b'a', b'b', 2, 2];
    unpack("svc diff16", bios::diff16_unfilter, &diff16, b"abcd");
    // A tree with the leaves "a" and "b", then one bit per byte.
    let huff = [0x28, 8, 0, 0, 1, 0xc0, b'a', b'b', 0, 0, 0, 0x65];
    unpack("svc huffman", bios::huff_uncomp, &huff, b"abbaabab");
}

fn check_affine() {
    let upright = BgAffineParams {
        orig_center_x: 100 << 8,
        orig_center_y: 80 << 8,
        center_x: 20,
        center_y: 10,
        params: AffineParams { scale_x: 0x100, scale_y: 0x100, angle: 0 },
    };
    let mut out = [BgAffineData::default()];
    bios::bg_affine_set(black_box(&[upright]), &mut out);
    let data = out[0];
    check(
        "svc bgaffineset",
        data.data == AffineData { pa: 0x100, pb: 0, pc: 0, pd: 0x100 }
            && (data.start_x, data.start_y) == (80 << 8, 70 << 8),
        format_args!("start {} {}", data.start_x >> 8, data.start_y >> 8),
    );
    let quarter = AffineParams { scale_x: 0x100, scale_y: 0x100, angle: 0x4000 };
    let mut matrix = [0i16; 4];
    // SAFETY: one matrix with its numbers next to each other.
    unsafe { bios::obj_affine_set(black_box(&[quarter]), matrix.as_mut_ptr(), 2) };
    let matrix = black_box(matrix);
    check("svc objaffineset", matrix == [0, -0x100, 0x100, 0], format_args!("{matrix:?}"));
}

fn check_system() {
    #[repr(C)]
    struct Wave {
        flags: u32,
        freq: u32,
    }
    let wave = Wave { flags: 0, freq: 8000 << 10 };
    // SAFETY: the header of a sample.
    let rates = [180, 168, 192]
        .map(|key| unsafe { bios::midi_key_to_freq((&raw const wave).cast(), black_box(key), 0) });
    check(
        "svc midikey2freq",
        rates == [8000 << 10, 4000 << 10, 16000 << 10],
        format_args!("{rates:?}"),
    );

    let checksum = bios::bios_checksum();
    check("svc checksum", checksum == 0xbaae_187f, format_args!("{checksum:#010x}"));

    // mGBA does not model the bias, so these only have to return.
    bios::sound_bias(false);
    bios::sound_bias(true);

    let color = (MM_PALRAM as usize + 2) as *mut u16;
    // SAFETY: a color that nothing shows. Only the palette is cleared.
    let cleared = unsafe {
        color.write_volatile(0x1234);
        let before = color.read_volatile();
        bios::register_ram_reset(SVC_CLEAR_PALRAM);
        (before, color.read_volatile())
    };
    crate::set_backdrop(crate::BLUE);
    check("svc ramreset", cleared == (0x1234, 0), format_args!("{cleared:x?}"));

    irq::set(IRQ_VBLANK, || {});
    irq::enable(IRQ_VBLANK);
    lcd::set_vblank_irq(true);
    bios::vblank_intr_wait();
    let first = lcd::vcount();
    while lcd::vcount() >= 160 {}
    bios::intr_wait(true, IRQ_VBLANK);
    let second = lcd::vcount();
    while lcd::vcount() >= 160 {}
    bios::halt();
    let third = lcd::vcount();
    check(
        "svc waits",
        first == 160 && second == 160 && third == 160,
        format_args!("woke in lines {first}, {second} and {third}"),
    );
}

pub fn check_all() {
    check_math();
    check_memory();
    check_compression();
    check_affine();
    check_system();
}
