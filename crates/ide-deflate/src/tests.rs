//! Vectors produced by the reference's own zlib (lib/zlib deflate.cpp,
//! trees.cpp, compress.cpp compiled unchanged with stub platform headers,
//! driven exactly like ByteArrayGlue.cpp's `_compressZlib` /
//! `_compressDeflate`).

use super::*;

include!("gen.rs");

/// (input, raw, level, output length, adler32 of the output).
const VECTORS: &[(&str, bool, i32, usize, u32)] = &[
    ("text", false, 9, 15043, 0x95f9_593b),
    ("text", true, 9, 15037, 0xa173_5578),
    ("text", false, 1, 21975, 0x9c52_3f04),
    ("text", false, 0, 100_027, 0xdb56_ef81),
    ("text", false, 6, 16051, 0xcfe5_be78),
    ("random", false, 9, 70031, 0xfe1d_0f1b),
    ("random", true, 9, 70025, 0x871e_0bc4),
    ("random", false, 1, 70031, 0xe880_0e42),
    ("random", false, 0, 70016, 0x95c0_0921),
    ("random", false, 6, 70031, 0xb9db_0edd),
    ("runs", false, 9, 1028, 0x1598_e775),
    ("runs", true, 9, 1022, 0x3240_e48a),
    ("runs", false, 1, 2407, 0xadcd_6a8c),
    ("runs", false, 0, 150_311, 0xa376_5e18),
    ("runs", false, 6, 1633, 0x9de8_457e),
    ("far", false, 9, 71998, 0xec0c_7c83),
    ("far", true, 9, 71992, 0x9868_795d),
    ("far", false, 1, 77196, 0x45e7_e2f3),
    ("far", false, 0, 200_200, 0x5de4_8962),
    ("far", false, 6, 71995, 0x928f_95ed),
    ("small", false, 9, 108, 0x6440_3041),
    ("small", true, 9, 102, 0x1e4e_2cf6),
    ("small", false, 1, 117, 0x9864_37a5),
    ("small", false, 0, 311, 0x542c_7825),
    ("small", false, 6, 108, 0x4a56_3003),
];

#[test]
fn reference_vectors() {
    let ins = inputs();
    for &(name, raw, level, len, sum) in VECTORS {
        let data = &ins.iter().find(|(n, _)| *n == name).unwrap().1;
        let out = if raw {
            raw_deflate(data, level)
        } else {
            zlib_compress(data, level)
        };
        assert_eq!(
            (out.len(), adler32(1, &out)),
            (len, sum),
            "{name} raw={raw} level={level}"
        );
    }
}

#[test]
fn small_exact() {
    assert_eq!(
        zlib_compress(b"hello hello hello hello", 9),
        [
            0x78, 0xda, 0xcb, 0x48, 0xcd, 0xc9, 0xc9, 0x57, 0xc8, 0x40, 0x27, 0x01, 0x68, 0x03,
            0x08, 0xb1
        ]
    );
    assert_eq!(
        zlib_compress(b"", 9),
        [0x78, 0xda, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01]
    );
    assert_eq!(raw_deflate(b"", 9), [0x03, 0x00]);
    let x: Vec<u8> = (0..=255u8).collect();
    let mut want = vec![0x01, 0x00, 0x01, 0xff, 0xfe];
    want.extend_from_slice(&x);
    assert_eq!(raw_deflate(&x, 9), want);
}

#[test]
fn adler() {
    assert_eq!(adler32(1, b""), 1);
    assert_eq!(adler32(1, b"Wikipedia"), 0x11e6_0398);
    let big = vec![0xffu8; 100_000];
    let mut a = 1;
    for c in big.chunks(777) {
        a = adler32(a, c);
    }
    assert_eq!(a, adler32(1, &big));
}
/// `Z_FILTERED` (this copy's addition), from zlib 1.3's `deflateInit2(level, Z_DEFLATED, 15,
/// 8, Z_FILTERED)` (its default-strategy output equals the vectors above): (input, level,
/// output length, adler32 of the output). Level 1 is `deflate_fast`, which ignores it.
const FILTERED: &[(&str, i32, usize, u32)] = &[
    ("text", 9, 15156, 0x5aab_a7c7),
    ("text", 6, 16211, 0xdd14_26e0),
    ("text", 1, 21975, 0x9c52_3f04),
    ("random", 9, 70031, 0x5418_0f1b),
    ("random", 6, 70031, 0x0fd6_0edd),
    ("runs", 9, 1028, 0x1598_e775),
    ("runs", 6, 1636, 0x2f11_4b3d),
    ("far", 9, 66664, 0xfa12_96d9),
    ("far", 6, 66665, 0x8862_51c6),
    ("small", 9, 95, 0x9e1a_2b0c),
    ("small", 6, 95, 0x8756_2ace),
];

#[test]
fn filtered_vectors() {
    let ins = inputs();
    for &(name, level, len, sum) in FILTERED {
        let data = &ins.iter().find(|(n, _)| *n == name).unwrap().1;
        let out = zlib_compress_filtered(data, level);
        assert_eq!(
            (out.len(), adler32(1, &out)),
            (len, sum),
            "{name} level={level}"
        );
    }
}
