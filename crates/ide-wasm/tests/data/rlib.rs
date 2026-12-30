//! A Rust library for the tests: allocation, strings, collections, formatting, and every
//! 64-bit and conversion operation, each reached through `ops64`, `ops32` and `opsf`.
//! Built by build.sh.
use std::collections::BTreeMap;
use std::fmt::Write;

#[unsafe(no_mangle)]
pub extern "C" fn alloc(n: usize) -> *mut u8 {
    let mut v = vec![0u8; n];
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// Word counts of a text, most frequent first, written over it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn words(p: *mut u8, n: usize, room: usize) -> usize {
    let text = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(p, n) }).to_lowercase();
    let mut m: BTreeMap<&str, u32> = BTreeMap::new();
    for w in text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        *m.entry(w).or_default() += 1;
    }
    let mut all: Vec<_> = m.into_iter().collect();
    all.sort_by_key(|&(w, c)| (std::cmp::Reverse(c), w));
    let mut s = String::new();
    for (w, c) in all {
        write!(s, "{w}={c} ").unwrap();
    }
    write!(s, "{:.3} {:e} {:?}", n as f64 / 7.0, 12345.678f64, 0.1f32 + 0.2f32).unwrap();
    let k = s.len().min(room);
    unsafe { std::slice::from_raw_parts_mut(p, k) }.copy_from_slice(&s.as_bytes()[..k]);
    k
}

#[unsafe(no_mangle)]
pub extern "C" fn ops64(op: i32, a: i64, b: i64) -> i64 {
    let (x, y) = (a as u64, b as u64);
    match op {
        0 => a.wrapping_add(b),
        1 => a.wrapping_sub(b),
        2 => a.wrapping_mul(b),
        3 => a.checked_div(b).unwrap_or(-9),
        4 => x.checked_div(y).unwrap_or(9) as i64,
        5 => a.checked_rem(b).unwrap_or(-8),
        6 => x.checked_rem(y).unwrap_or(8) as i64,
        7 => a & b,
        8 => a | b,
        9 => a ^ b,
        10 => a.wrapping_shl(b as u32),
        11 => a.wrapping_shr(b as u32),
        12 => x.wrapping_shr(b as u32) as i64,
        13 => a.rotate_left(b as u32),
        14 => a.rotate_right(b as u32),
        15 => (a < b) as i64 | ((a <= b) as i64) << 1 | ((a > b) as i64) << 2 | ((a >= b) as i64) << 3,
        16 => (x < y) as i64 | ((x <= y) as i64) << 1 | ((x > y) as i64) << 2 | ((x >= y) as i64) << 3,
        17 => (a == b) as i64 | ((a != b) as i64) << 1 | ((a == 0) as i64) << 2,
        18 => a.leading_zeros() as i64 | (a.trailing_zeros() as i64) << 8 | (a.count_ones() as i64) << 16,
        19 => (a as i8 as i64) ^ (b as i16 as i64) ^ ((b as i32 as i64) << 3),
        20 => (a as f64).to_bits() as i64,
        21 => (x as f64).to_bits() as i64,
        22 => (a as f32).to_bits() as i64,
        23 => (x as f32).to_bits() as i64,
        24 => f64::from_bits(x) as i64,
        25 => f64::from_bits(x) as u64 as i64,
        26 => f32::from_bits(a as u32) as i64,
        27 => f32::from_bits(a as u32) as u64 as i64,
        28 => (a << 7) ^ (a >> 9) ^ ((x >> 40) as i64) ^ (a << 32) ^ ((x >> 32) as i64) ^ a.rotate_left(45),
        29 => (a / 1000).wrapping_add((x / 10) as i64) ^ (a % 97),
        _ => ((a as i128 * b as i128) >> 64) as i64,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn ops32(op: i32, a: i32, b: i32) -> i32 {
    let (x, y) = (a as u32, b as u32);
    match op {
        0 => a.wrapping_add(b),
        1 => a.wrapping_sub(b),
        2 => a.wrapping_mul(b),
        3 => a.checked_div(b).unwrap_or(-9),
        4 => x.checked_div(y).unwrap_or(9) as i32,
        5 => a.checked_rem(b).unwrap_or(-8),
        6 => x.checked_rem(y).unwrap_or(8) as i32,
        7 => a.wrapping_shl(y) ^ a.wrapping_shr(y) ^ x.wrapping_shr(y) as i32,
        8 => a.rotate_left(y),
        9 => a.rotate_right(y),
        10 => (a < b) as i32 | ((a <= b) as i32) << 1 | ((a > b) as i32) << 2 | ((a >= b) as i32) << 3,
        11 => (x < y) as i32 | ((x <= y) as i32) << 1 | ((x > y) as i32) << 2 | ((x >= y) as i32) << 3,
        12 => (a.leading_zeros() | a.trailing_zeros() << 8 | a.count_ones() << 16) as i32,
        13 => (a as i8 as i32) ^ ((b as i16 as i32) << 2),
        14 => if a > b { a.max(17) } else { b.min(-3) },
        15 => (a as f32).to_bits() as i32,
        16 => (x as f32).to_bits() as i32,
        17 => (a / 7) ^ (x / 11) as i32 ^ (a % 1000) ^ (x % 77) as i32,
        _ => f32::from_bits(x) as i32 ^ f32::from_bits(y) as u32 as i32,
    }
}

/// The bits of an operation on two f64s; from 20 on, on two f32s.
#[unsafe(no_mangle)]
pub extern "C" fn opsf(op: i32, a: f64, b: f64) -> i64 {
    let (x, y) = (a as f32, b as f32);
    let d = |v: f64| if v.is_nan() { -1 } else { v.to_bits() as i64 };
    let s = |v: f32| if v.is_nan() { -1 } else { v.to_bits() as i64 };
    match op {
        0 => d(a + b),
        1 => d(a - b),
        2 => d(a * b),
        3 => d(a / b),
        4 => d(a.min(b)),
        5 => d(a.max(b)),
        6 => d(a.floor()),
        7 => d(a.ceil()),
        8 => d(a.trunc()),
        9 => d(a.round_ties_even()),
        10 => d(a.abs().sqrt()),
        11 => d(-a),
        12 => d(if b.is_nan() { a } else { a.copysign(b) }),
        13 => (a < b) as i64 | ((a <= b) as i64) << 1 | ((a > b) as i64) << 2 | ((a >= b) as i64) << 3 | ((a == b) as i64) << 4 | ((a != b) as i64) << 5,
        14 => a as i32 as i64 ^ ((b as u32 as i64) << 20),
        15 => a as i64,
        16 => a as u64 as i64,
        20 => s(x + y),
        21 => s(x - y),
        22 => s(x * y),
        23 => s(x / y),
        24 => s(x.abs().sqrt()),
        25 => s(x.floor()),
        26 => s(x.round_ties_even()),
        27 => d(x as f64 * b),
        28 => s(x * y + x - y / x),
        _ => (x < y) as i64 | ((!(x >= y)) as i64) << 1 | ((x == y) as i64) << 2,
    }
}
