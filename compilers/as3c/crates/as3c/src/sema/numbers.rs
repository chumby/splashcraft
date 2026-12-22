//! Number literals: `ActionBlockEmitter.getValueOfNumberLiteral` / `getDoubleValueOrInt`, the
//! `NumberConstant` classes, and Java's `Double.valueOf` grammar.

use super::cx::Cx;
use super::world::ObjId;

/// ASC `NumberConstant` (decimal is not supported: es4_numerics is off for AVM2 targets).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NumberConstant {
    Int(i32),
    Uint(i64),
    Double(f64),
}

impl NumberConstant {
    pub fn double_value(self) -> f64 {
        match self {
            NumberConstant::Int(i) => i as f64,
            NumberConstant::Uint(u) => u as f64,
            NumberConstant::Double(d) => d,
        }
    }

    pub fn int_value(self) -> i32 {
        match self {
            NumberConstant::Int(i) => i,
            NumberConstant::Uint(u) => u as i32,
            NumberConstant::Double(d) => d as i32,
        }
    }

    pub fn uint_value(self) -> i64 {
        match self {
            NumberConstant::Int(i) => i as i64,
            NumberConstant::Uint(u) => u,
            NumberConstant::Double(d) => ((d as i64) as i32) as i64,
        }
    }

    /// `toString()`.
    pub fn to_java_string(self) -> String {
        match self {
            NumberConstant::Int(i) => i.to_string(),
            NumberConstant::Uint(u) => u.to_string(),
            NumberConstant::Double(d) => {
                if d.is_nan() {
                    "NaN".into()
                } else {
                    as3c_abc::java::double_to_string(d)
                }
            }
        }
    }
}

/// Java `Double.valueOf(String)` / `Double.parseDouble`: `None` where Java throws
/// `NumberFormatException`.
pub fn java_parse_double(s: &str) -> Option<f64> {
    let t = s.trim_matches(|c: char| c <= ' ');
    if t.is_empty() {
        return None;
    }
    let (neg, body) = match t.as_bytes()[0] {
        b'-' => (true, &t[1..]),
        b'+' => (false, &t[1..]),
        _ => (false, t),
    };
    let v = if body == "NaN" {
        f64::NAN
    } else if body == "Infinity" {
        f64::INFINITY
    } else if body.starts_with("0x") || body.starts_with("0X") {
        parse_hex_float(&body[2..])?
    } else {
        let b = body.strip_suffix(['f', 'F', 'd', 'D']).unwrap_or(body);
        // digits [. digits] [e [sign] digits], at least one digit in the mantissa
        let bytes = b.as_bytes();
        let mut i = 0;
        let mut digits = 0;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
            digits += 1;
        }
        if i < bytes.len() && bytes[i] == b'.' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
                digits += 1;
            }
        }
        if digits == 0 {
            return None;
        }
        if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
            i += 1;
            if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                i += 1;
            }
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i == start {
                return None;
            }
        }
        if i != bytes.len() {
            return None;
        }
        b.parse::<f64>().ok()?
    };
    Some(if neg { -v } else { v })
}

/// The part of a Java hex float after `0x`: hex digits, optional `.`, then a required
/// `p` exponent, then an optional `fFdD` suffix.
fn parse_hex_float(s: &str) -> Option<f64> {
    let s = s.strip_suffix(['f', 'F', 'd', 'D']).unwrap_or(s);
    let p = s.find(['p', 'P'])?;
    let (mant, exp) = (&s[..p], &s[p + 1..]);
    let exp: i32 = exp.parse().ok()?;
    let mut v = 0f64;
    let mut frac_digits = 0;
    let mut seen_dot = false;
    let mut any = false;
    for c in mant.chars() {
        if c == '.' {
            if seen_dot {
                return None;
            }
            seen_dot = true;
            continue;
        }
        let d = c.to_digit(16)?;
        any = true;
        v = v * 16.0 + d as f64;
        if seen_dot {
            frac_digits += 1;
        }
    }
    if !any {
        return None;
    }
    Some(v * 2f64.powi(exp - 4 * frac_digits))
}

/// Java `Character.digit(c, 16)`.
fn un_hex(c: u16) -> i32 {
    match char::from_u32(c as u32).and_then(|c| c.to_digit(16)) {
        Some(d) => d as i32,
        None => -1,
    }
}

impl Cx {
    /// `getValueOfNumberLiteral(str, ppType, numberUsage)` with es4_numerics off: the value and
    /// the literal's type (int or Number).
    pub fn number_literal(&mut self, s: &[u16]) -> Result<(NumberConstant, ObjId), NumberFormat> {
        self.double_value_or_int(s, false)
    }

    fn double_value_or_int(&mut self, s: &[u16], force: bool) -> Result<(NumberConstant, ObjId), NumberFormat> {
        let st = String::from_utf16_lossy(s);
        let dt = self.double_type();
        if st == "NaN" {
            return Ok((NumberConstant::Double(f64::NAN), dt));
        } else if st == "Infinity" {
            return Ok((NumberConstant::Double(f64::INFINITY), dt));
        } else if st == "-Infinity" {
            return Ok((NumberConstant::Double(f64::NEG_INFINITY), dt));
        }
        let has = |c: char| st.contains(c);
        let mut is_int = false;
        let mut sum: f64 = 0.0;
        if (has('.') || has('e') || has('E') || s.len() > 10) && !(has('x') || has('X')) {
            sum = java_parse_double(&st).ok_or(NumberFormat)?;
        } else {
            is_int = true;
            let mut base = 10;
            let mut start = 0usize;
            let mut len = s.len();
            let mut negative = false;
            if len > 1 {
                let c0 = s[0];
                if c0 == '-' as u16 || c0 == '+' as u16 {
                    start += 1;
                    if c0 == '-' as u16 {
                        negative = true;
                    }
                }
            }
            if len > 2 && s[start] == '0' as u16 {
                start += 1;
                let c0 = *s.get(start).ok_or(NumberFormat)?;
                if c0 == 'x' as u16 || c0 == 'X' as u16 {
                    base = 16;
                    start += 1;
                }
            }
            while start + 1 < len && s[start] == '0' as u16 {
                start += 1;
            }
            let str2: Vec<u16> = s.get(start..len).ok_or(NumberFormat)?.to_vec();
            len -= start;
            let mut new_digit: i32 = 0;
            match base {
                10 => {
                    for &c in &str2[..len] {
                        new_digit = c as i32 - '0' as i32;
                        sum = sum * base as f64 + new_digit as f64;
                    }
                    if sum > 2147483647.0 {
                        sum = java_parse_double(&String::from_utf16_lossy(&str2)).ok_or(NumberFormat)?;
                    }
                }
                _ => {
                    let mut end = 0usize;
                    while end * 4 < 53 {
                        if end >= len {
                            break;
                        }
                        new_digit = un_hex(str2[end]);
                        sum = sum * base as f64 + new_digit as f64;
                        end += 1;
                    }
                    if end < len {
                        let bit53 = new_digit & 1;
                        new_digit = un_hex(str2[end]);
                        let bit54 = (new_digit & 0x8) >> 3;
                        let mut round_up = (new_digit & 0x7) != 0;
                        let mut factor = base as f64;
                        end += 1;
                        while end < len {
                            new_digit = un_hex(str2[end]);
                            round_up |= new_digit != 0;
                            factor *= base as f64;
                            end += 1;
                        }
                        round_up = bit54 != 0 && (bit53 != 0 || round_up);
                        sum += if round_up { 1.0 } else { 0.0 };
                        sum *= factor;
                    }
                }
            }
            if negative {
                if sum == 0.0 {
                    sum = -0.0;
                    is_int = false;
                } else {
                    sum = -sum;
                }
            }
        }
        if !force && is_int {
            let ival = sum as i64;
            if (i32::MIN as i64) <= ival && ival <= i32::MAX as i64 {
                let it = self.int_type();
                return Ok((NumberConstant::Int(ival as i32), it));
            }
        }
        let d = if sum.is_nan() {
            f64::NAN
        } else if sum.is_infinite() {
            if s.first() == Some(&('-' as u16)) { f64::NEG_INFINITY } else { f64::INFINITY }
        } else {
            sum
        };
        Ok((NumberConstant::Double(d), dt))
    }
}

/// Java's `NumberFormatException` (or an index exception) from parsing a number string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NumberFormat;
