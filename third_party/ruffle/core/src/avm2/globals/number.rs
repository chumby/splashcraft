//! `Number` impl

use crate::avm2::activation::Activation;
use crate::avm2::error::{make_error_1002, make_error_1003};
use crate::avm2::function::FunctionArgs;
use crate::avm2::parameters::ParametersExt;
use crate::avm2::value::Value;
use crate::avm2::{AvmString, Error};
use ruffle_macros::istr;

pub fn number_constructor<'gc>(
    activation: &mut Activation<'_, 'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let number_value = args
        .get_optional(0)
        .unwrap_or(Value::Integer(0))
        .coerce_to_number(activation)?;

    Ok(number_value.into())
}

macro_rules! define_math_functions {
    ($($name:ident),* $(,)?) => {
        $(
            pub fn $name<'gc>(
                activation: &mut Activation<'_, 'gc>,
                this: Value<'gc>,
                args: FunctionArgs<'_, 'gc>,
            ) -> Result<Value<'gc>, Error<'gc>> {
                crate::avm2::globals::math::$name(activation, this, args)
            }
        )*
    };
}

define_math_functions!(
    abs, acos, asin, atan, atan2, ceil, cos, exp, floor, log, max, min, pow, random, round, sin,
    sqrt, tan
);

pub fn call_handler<'gc>(
    activation: &mut Activation<'_, 'gc>,
    _this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    Ok(args
        .get_optional(0)
        .unwrap_or(Value::Number(0.0))
        .coerce_to_number(activation)?
        .into())
}

/// SplashCraft: the exact decimal digits of `number` (finite, not 0) without its sign, with zeros
/// after them, and the power of ten of the first.
fn exact_digits(number: f64) -> (String, i32) {
    // (No number has more than 767.)
    let text = format!("{:.780e}", number.abs());
    let (mantissa, exponent) = text.split_once('e').unwrap();
    (mantissa.replace('.', ""), exponent.parse().unwrap())
}

/// SplashCraft: `digits` as a number with an exponent, which is left out when it is 0.
fn scientific(number: f64, digits: &str, exponent: i32) -> String {
    let sign = if number < 0.0 { "-" } else { "" };
    let (first, rest) = digits.split_at(1);
    let point = if rest.is_empty() { "" } else { "." };
    match exponent {
        0 => format!("{sign}{first}{point}{rest}"),
        _ => format!("{sign}{first}{point}{rest}e{exponent:+}"),
    }
}

fn to_exponential(number: f64, digits: usize) -> String {
    match (number, digits) {
        (0.0, 0) => "1e-15".to_owned(),
        (0.0, _) => format!("0.{}e-16", "0".repeat(digits)),
        // SplashCraft: cut off, not rounded, as in the real player.
        _ => {
            let (exact, exponent) = exact_digits(number);
            scientific(number, &exact[..=digits], exponent)
        }
    }
}

fn to_fixed(number: f64, digits: usize) -> String {
    // SplashCraft: halves away from zero, as the real player (Rust's go to the even digit). A
    // number is exactly half way if it ends at the next decimal place, with a 5; then it has no
    // more binary places than that.
    let next = digits + 1;
    let tie = (number * 2f64.powi(next as i32)).fract() == 0.0
        && format!("{number:.next$}").ends_with('5');
    let number = match number {
        n if !tie => n + 0.0,
        n if n > 0.0 => n.next_up(),
        n => n.next_down(),
    };
    format!("{number:.digits$}")
}

/// SplashCraft: as the real player: rounded, halves away from zero, zeros at the end kept. The
/// size before rounding decides how it is written, so 9.99 with 2 digits is 10.0.
fn to_precision(number: f64, wanted_digits: usize) -> String {
    if number == 0.0 {
        return format!("0.{}", "0".repeat(wanted_digits));
    }
    let (exact, exponent) = exact_digits(number);
    let decimals = wanted_digits as i32 - 1 - exponent;
    if decimals >= 0 {
        return to_fixed(number, decimals as usize);
    }

    // (At most 21 digits: they fit.)
    let mut rounded: u128 = exact[..wanted_digits].parse().unwrap();
    if exact.as_bytes()[wanted_digits] >= b'5' {
        rounded += 1;
    }
    // The real player gives "0.e+3" for 999.9 with 2 digits; this, 1.0e+3.
    let text = rounded.to_string();
    let carried = text.len() > wanted_digits;
    scientific(
        number,
        &text[..wanted_digits],
        exponent + i32::from(carried),
    )
}

/// Implements `Number._convert`
pub fn _convert<'gc>(
    activation: &mut Activation<'_, 'gc>,
    _this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let number = args.get_f64(0);
    let digits = args.get_i32(1);

    // mode 0: toExponential
    // mode 1: toFixed
    // mode 2: toPrecision
    let mode = args.get_i32(2);

    if !(0..=20).contains(&if mode == 2 { digits - 1 } else { digits }) {
        return Err(make_error_1002(activation));
    }

    if !number.is_finite() {
        return Ok(Value::from(number).coerce_to_string(activation)?.into());
    }

    let digits = digits as usize;
    let result = match mode {
        0 => to_exponential(number, digits),
        1 => to_fixed(number, digits),
        2 => to_precision(number, digits),
        _ => unreachable!(),
    };

    Ok(AvmString::new_utf8(activation.gc(), result).into())
}

pub fn print_with_radix<'gc>(
    activation: &mut Activation<'_, 'gc>,
    mut number: f64,
    radix: usize,
) -> Result<AvmString<'gc>, Error<'gc>> {
    if radix == 10 {
        return Value::from(number).coerce_to_string(activation);
    }

    if number.is_nan() {
        return Ok(istr!("NaN"));
    }

    if number.is_infinite() {
        if number < 0.0 {
            return Ok(istr!("-Infinity"));
        } else if number > 0.0 {
            return Ok(istr!("Infinity"));
        }
    }

    let mut digits = vec![];
    let sign = number.signum();
    number = number.abs();

    loop {
        let digit = number % radix as f64;
        number /= radix as f64;

        const DIGIT_CHARS: [char; 36] = [
            '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'a', 'b', 'c', 'd', 'e', 'f', 'g',
            'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p', 'q', 'r', 's', 't', 'u', 'v', 'w', 'x',
            'y', 'z',
        ];

        digits.push(*DIGIT_CHARS.get(digit as usize).unwrap());

        if number < 1.0 {
            break;
        }
    }

    if sign < 0.0 {
        digits.push('-');
    }

    let formatted: String = digits.into_iter().rev().collect();

    Ok(AvmString::new_utf8(activation.gc(), formatted))
}

/// Implements `Number.prototype.toString`
pub fn to_string<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let number = this.as_f64();

    let radix = args.get_value(0).coerce_to_i32(activation)?;

    if radix < 2 || radix > 36 {
        return Err(make_error_1003(activation, radix));
    }

    Ok(print_with_radix(activation, number, radix as usize)?.into())
}

/// Implements `Number.prototype.valueOf`
pub fn value_of<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    Ok(this)
}
