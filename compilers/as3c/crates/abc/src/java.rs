//! Java behaviour that ASC's ABC code depends on: how `new String(bytes, "UTF8")` decodes
//! (malformed input becomes U+FFFD, following the JDK's `String.decodeUTF8_UTF16`), how
//! `String.getBytes("UTF8")` encodes (an unpaired surrogate becomes `?`), and how
//! `Double.toString` formats (JDK 19 and later: the shortest decimal that rounds to the value,
//! with at least two digits when one would do).

const REPL: u16 = 0xFFFD;

fn is_cont(b: u8) -> bool {
    b & 0xc0 == 0x80
}

/// Decode UTF-8 to UTF-16 the way `new String(bytes, "UTF8")` does.
pub fn decode_utf8(src: &[u8]) -> Vec<u16> {
    let sl = src.len();
    let mut dst = Vec::with_capacity(sl);
    let mut sp = 0;
    while sp < sl {
        let b1 = src[sp];
        sp += 1;
        if b1 < 0x80 {
            dst.push(b1 as u16);
        } else if b1 >> 5 == 0b110 && b1 & 0x1e != 0 {
            if sp < sl {
                let b2 = src[sp];
                sp += 1;
                if !is_cont(b2) {
                    dst.push(REPL);
                    sp -= 1;
                } else {
                    dst.push(((b1 as u16 & 0x1f) << 6) | (b2 as u16 & 0x3f));
                }
                continue;
            }
            dst.push(REPL);
            break;
        } else if b1 >> 4 == 0b1110 {
            if sp + 1 < sl {
                let b2 = src[sp];
                let b3 = src[sp + 1];
                sp += 2;
                if (b1 == 0xe0 && b2 & 0xe0 == 0x80) || !is_cont(b2) || !is_cont(b3) {
                    dst.push(REPL);
                    // malformed3: back up to just after b1, then skip 1 or 2.
                    sp -= 2;
                    sp += if (b1 == 0xe0 && b2 & 0xe0 == 0x80) || !is_cont(b2) { 0 } else { 1 };
                } else {
                    let c = ((b1 as u16 & 0x0f) << 12) | ((b2 as u16 & 0x3f) << 6) | (b3 as u16 & 0x3f);
                    dst.push(if (0xD800..=0xDFFF).contains(&c) { REPL } else { c });
                }
                continue;
            }
            if sp < sl && ((b1 == 0xe0 && src[sp] & 0xe0 == 0x80) || !is_cont(src[sp])) {
                dst.push(REPL);
                continue;
            }
            dst.push(REPL);
            break;
        } else if b1 >> 3 == 0b11110 {
            if sp + 2 < sl {
                let (b2, b3, b4) = (src[sp], src[sp + 1], src[sp + 2]);
                sp += 3;
                let uc = ((b1 as u32 & 0x07) << 18) | ((b2 as u32 & 0x3f) << 12) | ((b3 as u32 & 0x3f) << 6) | (b4 as u32 & 0x3f);
                if !is_cont(b2) || !is_cont(b3) || !is_cont(b4) || !(0x10000..=0x10FFFF).contains(&uc) {
                    dst.push(REPL);
                    // malformed4: back up to just after b1, then skip 0, 1 or 2 more.
                    sp -= 3;
                    let bad2 = b1 > 0xf4 || (b1 == 0xf0 && !(0x90..=0xbf).contains(&b2)) || (b1 == 0xf4 && b2 & 0xf0 != 0x80) || !is_cont(b2);
                    sp += if bad2 {
                        0
                    } else if !is_cont(b3) {
                        1
                    } else {
                        2
                    };
                } else {
                    let u = uc - 0x10000;
                    dst.push(0xD800 | (u >> 10) as u16);
                    dst.push(0xDC00 | (u & 0x3ff) as u16);
                }
                continue;
            }
            if b1 > 0xf4
                || (sp < sl && {
                    let b2 = src[sp];
                    (b1 == 0xf0 && !(0x90..=0xbf).contains(&b2)) || (b1 == 0xf4 && b2 & 0xf0 != 0x80) || !is_cont(b2)
                })
            {
                dst.push(REPL);
                continue;
            }
            sp += 1;
            dst.push(REPL);
            if sp < sl && !is_cont(src[sp]) {
                continue;
            }
            break;
        } else {
            dst.push(REPL);
        }
    }
    dst
}

/// Encode UTF-16 to UTF-8 the way `String.getBytes("UTF8")` does: an unpaired surrogate
/// becomes `?`.
pub fn encode_utf8(units: &[u16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(units.len());
    let mut i = 0;
    while i < units.len() {
        let u = units[i];
        i += 1;
        let c: u32 = if (0xD800..0xDC00).contains(&u) {
            match units.get(i) {
                Some(&l) if (0xDC00..0xE000).contains(&l) => {
                    i += 1;
                    0x10000 + (((u as u32) - 0xD800) << 10) + (l as u32 - 0xDC00)
                }
                _ => '?' as u32,
            }
        } else if (0xDC00..0xE000).contains(&u) {
            '?' as u32
        } else {
            u as u32
        };
        // c is a valid scalar value here.
        let ch = char::from_u32(c).unwrap_or('?');
        let mut buf = [0u8; 4];
        out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
    }
    out
}

/// UTF-16 to a Rust string for printing, as Java's UTF-8 `PrintStream` would write it.
pub fn utf16_to_string(units: &[u16]) -> String {
    String::from_utf8_lossy(&encode_utf8(units)).into_owned()
}

/// `Double.toString(d)`.
pub fn double_to_string(d: f64) -> String {
    if d.is_nan() {
        return "NaN".into();
    }
    if d.is_infinite() {
        return if d > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    if d == 0.0 {
        return if d.is_sign_negative() { "-0.0".into() } else { "0.0".into() };
    }
    let a = d.abs();
    // Java picks, among the decimals of minimal length (but at least two digits) that round to
    // the value, the one closest to it, ties to an even last digit. Rust's shortest formatting
    // gives the length; its fixed-precision formatting rounds exactly, half to even.
    let (mut digits, mut exp) = sci_digits(&format!("{a:e}"));
    let n = digits.len().max(2);
    let fixed = format!("{a:.*e}", n - 1);
    if fixed.parse::<f64>().ok() == Some(a) {
        (digits, exp) = sci_digits(&fixed);
    }
    while digits.len() > 1 && digits.ends_with('0') {
        digits.pop();
    }
    let mut s = String::new();
    if d < 0.0 {
        s.push('-');
    }
    if (1e-3..1e7).contains(&a) {
        if exp >= 0 {
            let e = exp as usize;
            if digits.len() > e + 1 {
                s.push_str(&digits[..=e]);
                s.push('.');
                s.push_str(&digits[e + 1..]);
            } else {
                s.push_str(&digits);
                for _ in digits.len()..=e {
                    s.push('0');
                }
                s.push_str(".0");
            }
        } else {
            s.push_str("0.");
            for _ in 0..(-exp - 1) {
                s.push('0');
            }
            s.push_str(&digits);
        }
    } else {
        s.push_str(&digits[..1]);
        s.push('.');
        s.push_str(if digits.len() > 1 { &digits[1..] } else { "0" });
        s.push('E');
        s.push_str(&exp.to_string());
    }
    s
}

/// Split Rust's `{:e}` output ("1.2345e-5") into ("12345", -5).
fn sci_digits(s: &str) -> (String, i32) {
    let (m, e) = s.split_once('e').unwrap_or((s, "0"));
    let digits: String = m.chars().filter(|c| c.is_ascii_digit()).collect();
    (digits, e.parse().unwrap_or(0))
}

/// Escape UTF-16 for legacy 5.5 dumps: printable ASCII as is, `\` doubled, everything else as
/// `\uXXXX`.
pub fn esc(units: &[u16]) -> String {
    let mut s = String::with_capacity(units.len());
    for &c in units {
        if c == b'\\' as u16 {
            s.push_str("\\\\");
        } else if (0x20..0x7f).contains(&c) {
            s.push(c as u8 as char);
        } else {
            s.push_str(&format!("\\u{c:04x}"));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doubles() {
        for (d, s) in [
            (1.0, "1.0"),
            (0.1, "0.1"),
            (100.0, "100.0"),
            (1e7, "1.0E7"),
            (1.5e-4, "1.5E-4"),
            (0.001, "0.001"),
            (123456.789, "123456.789"),
            (f64::MIN_POSITIVE * f64::EPSILON, "4.9E-324"),
            (2e22, "2.0E22"),
            (-3.25, "-3.25"),
            (f64::MAX, "1.7976931348623157E308"),
        ] {
            assert_eq!(double_to_string(d), s, "{d:e}");
        }
    }

    #[test]
    fn utf8() {
        assert_eq!(decode_utf8(b"ab"), vec![97, 98]);
        assert_eq!(decode_utf8(&[0xed, 0xa0, 0x80]), vec![REPL]);
        assert_eq!(encode_utf8(&[b'x' as u16, 0xD800, b'y' as u16]), b"x?y");
        assert_eq!(encode_utf8(&[0xD83D, 0xDE00]), "\u{1F600}".as_bytes());
    }
}
