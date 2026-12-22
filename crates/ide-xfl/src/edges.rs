//! The XFL edge-string codec: the `edges` attribute of `<Edge>`.
//!
//! Grammar, as found in the corpus (legacy 5 and later):
//!
//! - `!x y` moves to a point, `|x y` or `/x y` draws a line, and `[cx cy x y` or `]cx cy x y`
//!   draws a quadratic curve.
//! - `S<n>` after a point is a selection mark (legacy 5.5 stores which edges were selected).
//! - Whitespace (spaces, newlines) may separate any two tokens.
//! - A coordinate is in twips, written either as a decimal (`-170.5`) or as `#hex.frac`:
//!   a 24.8 two's-complement fixed-point number, with the fraction's trailing zero dropped
//!   (`#FFFF9B.95` is −100.418, `#14.2` is 20.125).
//!
//! Legacy 5.5 holds coordinates as 24.8 fixed point, so [`Coord`] does too: every value in the
//! corpus is exact. A decimal off that grid is rounded to the nearest 1/256 twip.
//!
//! [`write()`] produces the form legacy 5.5 writes: integers and halves in decimal, other values in
//! hex, `!` and `|` and `[` with no separators between commands. On the corpus (`splashcraft-cli
//! edges`: 1,654 documents, 231,799 strings, 1.4 M segments) every string parses and 99.1% are
//! written back with legacy 5.5's own spelling (whitespace aside). The rest are variants that hold
//! the same values: older writers use `/` for lines and spell some control points as decimal
//! quarters (`474.75`).
//!
//! Legacy 5.5's line wrapping is done when a file is written (`xml::wrap_edges`), as it depends on
//! the strings written before in the same file.

use std::fmt::{self, Write as _};

/// A coordinate in 1/256 twip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Coord(pub i32);

impl Coord {
    pub fn from_twips(t: f64) -> Self {
        Self((t * 256.0).round() as i32)
    }

    pub fn twips(self) -> f64 {
        f64::from(self.0) / 256.0
    }

    pub fn pixels(self) -> f64 {
        self.twips() / 20.0
    }
}

/// A shape tween's point coordinate (`<MorphSegment>`, `<MorphCurves>`, `<MorphHint>`),
/// `v`/256 as edge coordinates are spelled: an integer as one, else the shorter of the
/// decimal and the `#hex.frac` spelling, the decimal on a tie (all 3,408 point values of the
/// corpus's morphs).
pub fn morph_number(v: i64) -> String {
    if v % 256 == 0 {
        return (v / 256).to_string();
    }
    let hex = Coord(v as i32).to_string();
    // A multiple of 1/256 is exact in a double, and Rust prints it in full.
    let dec = format!("{}", v as f64 / 256.0);
    if dec.len() <= hex.len() { dec } else { hex }
}

/// A shape tween's point (`startPointA="#1.9, #1.9"`) in whole twips: its coordinates are
/// spelled as edge coordinates but count twips, not 1/256 twip (`#F.A` is 4000 twips,
/// `4.5` is 1152).
pub fn morph_point(s: &str) -> Option<(i64, i64)> {
    let (x, y) = s.split_once(',')?;
    let one = |t: &str| -> Option<i64> {
        let mut p = Parser {
            b: t.trim().as_bytes(),
            i: 0,
        };
        let c = p.coord().ok()?;
        (p.i == p.b.len()).then_some(i64::from(c.0))
    };
    Some((one(x)?, one(y)?))
}

impl fmt::Display for Coord {
    /// Legacy 5.5's spelling: decimal for integers and halves, `#hex.frac` otherwise.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let v = self.0;
        if v & 0xFF == 0 {
            write!(f, "{}", v >> 8)
        } else if v & 0x7F == 0 {
            // A half: v = 256n + 128 for the integer part n (towards −∞).
            let n = v >> 8;
            if n < 0 {
                write!(f, "-{}.5", -(n + 1))
            } else {
                write!(f, "{n}.5")
            }
        } else {
            let u = v as u32;
            write!(f, "#{:X}.", (u >> 8) & 0xFF_FFFF)?;
            let frac = u & 0xFF;
            if frac & 0xF == 0 {
                write!(f, "{:X}", frac >> 4)
            } else {
                write!(f, "{frac:02X}")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Point {
    pub x: Coord,
    pub y: Coord,
}

impl Point {
    pub fn new(x: Coord, y: Coord) -> Self {
        Self { x, y }
    }
}

/// One command of an edge string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    Move(Point),
    Line(Point),
    /// Quadratic curve: control point, then end point.
    Curve(Point, Point),
    /// `S<n>`: selection mark on the preceding point.
    Select(u32),
}

/// One drawn segment, with its start point resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub from: Point,
    /// The control point of a quadratic curve; `None` for a straight line.
    pub ctrl: Option<Point>,
    pub to: Point,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("edge string at byte {pos}: {msg}")]
pub struct ParseError {
    pub pos: usize,
    pub msg: &'static str,
}

/// Parses an edge string.
pub fn parse(s: &str) -> Result<Vec<Cmd>, ParseError> {
    let mut p = Parser {
        b: s.as_bytes(),
        i: 0,
    };
    let mut out = Vec::new();
    loop {
        p.skip_ws();
        let Some(&c) = p.b.get(p.i) else {
            return Ok(out);
        };
        let start = p.i;
        p.i += 1;
        let cmd = match c {
            b'!' => Cmd::Move(p.point()?),
            b'|' | b'/' => Cmd::Line(p.point()?),
            b'[' | b']' => {
                let c = p.point()?;
                Cmd::Curve(c, p.point()?)
            }
            b'S' => Cmd::Select(p.uint()?),
            _ => {
                return Err(ParseError {
                    pos: start,
                    msg: "unknown command",
                });
            }
        };
        out.push(cmd);
    }
}

/// Writes commands as legacy 5.5 does.
pub fn write(cmds: &[Cmd]) -> String {
    let mut s = String::new();
    for c in cmds {
        // Writing to a String cannot fail.
        let _ = match c {
            Cmd::Move(p) => write!(s, "!{} {}", p.x, p.y),
            Cmd::Line(p) => write!(s, "|{} {}", p.x, p.y),
            Cmd::Curve(c, p) => write!(s, "[{} {} {} {}", c.x, c.y, p.x, p.y),
            Cmd::Select(n) => write!(s, "S{n}"),
        };
    }
    s
}

/// The drawn segments of a command list. A line or curve before any move starts at (0, 0).
pub fn segments(cmds: &[Cmd]) -> impl Iterator<Item = Segment> + '_ {
    let mut pen = Point::default();
    cmds.iter().filter_map(move |c| match *c {
        Cmd::Move(p) => {
            pen = p;
            None
        }
        Cmd::Line(to) => {
            let from = std::mem::replace(&mut pen, to);
            Some(Segment {
                from,
                ctrl: None,
                to,
            })
        }
        Cmd::Curve(ctrl, to) => {
            let from = std::mem::replace(&mut pen, to);
            Some(Segment {
                from,
                ctrl: Some(ctrl),
                to,
            })
        }
        Cmd::Select(_) => None,
    })
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while self.b.get(self.i).is_some_and(u8::is_ascii_whitespace) {
            self.i += 1;
        }
    }

    fn err(&self, msg: &'static str) -> ParseError {
        ParseError { pos: self.i, msg }
    }

    fn point(&mut self) -> Result<Point, ParseError> {
        let x = self.coord()?;
        let y = self.coord()?;
        Ok(Point { x, y })
    }

    fn take_while(&mut self, f: impl Fn(u8) -> bool) -> &'a str {
        let b = self.b;
        let start = self.i;
        while self.b.get(self.i).is_some_and(|&c| f(c)) {
            self.i += 1;
        }
        // Only ASCII bytes pass the predicates used here.
        std::str::from_utf8(&b[start..self.i]).unwrap_or("")
    }

    fn uint(&mut self) -> Result<u32, ParseError> {
        let digits = self.take_while(|c| c.is_ascii_digit());
        digits.parse().map_err(|_| self.err("expected a number"))
    }

    fn coord(&mut self) -> Result<Coord, ParseError> {
        self.skip_ws();
        if self.b.get(self.i) == Some(&b'#') {
            self.i += 1;
            let int = self.take_while(|c| c.is_ascii_hexdigit());
            if int.is_empty() || int.len() > 8 {
                return Err(self.err("bad hex coordinate"));
            }
            let len = int.len();
            let mut v = u32::from_str_radix(int, 16).map_err(|_| self.err("bad hex coordinate"))?;
            if len == 6 && v & 0x80_0000 != 0 {
                v |= 0xFF00_0000; // sign-extend the 24-bit integer part
            }
            let mut frac = 0u32;
            if self.b.get(self.i) == Some(&b'.') {
                self.i += 1;
                let f = self.take_while(|c| c.is_ascii_hexdigit());
                let f2 = f.get(..f.len().min(2)).unwrap_or("");
                if !f2.is_empty() {
                    frac = u32::from_str_radix(f2, 16).map_err(|_| self.err("bad hex fraction"))?;
                    if f2.len() == 1 {
                        frac <<= 4;
                    }
                }
            }
            Ok(Coord(((v << 8) | frac) as i32))
        } else {
            let num = self.take_while(|c| c.is_ascii_digit() || c == b'-' || c == b'.');
            let t: f64 = num.parse().map_err(|_| self.err("expected a coordinate"))?;
            Ok(Coord::from_twips(t))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(t: f64) -> Coord {
        Coord::from_twips(t)
    }

    #[test]
    fn hex_coordinates() {
        let cmds = parse("!#FFFF9B.95 #14.2").unwrap();
        let Cmd::Move(p) = cmds[0] else { panic!() };
        assert_eq!(p.x, Coord(-(0x64 << 8) - 0x6B)); // 0xFFFF9B95 as i32
        assert_eq!(p.x.0, 0xFFFF_9B95_u32 as i32);
        assert_eq!(p.y, Coord(0x1420));
        assert_eq!(write(&cmds), "!#FFFF9B.95 #14.2");
    }

    #[test]
    fn decimal_spelling() {
        for (t, s) in [
            (0.0, "0"),
            (12.0, "12"),
            (-7.0, "-7"),
            (0.5, "0.5"),
            (-0.5, "-0.5"),
            (-170.5, "-170.5"),
            (498.5, "498.5"),
        ] {
            assert_eq!(c(t).to_string(), s, "{t}");
            assert_eq!(
                parse(&format!("!{s} {s}")).unwrap()[0],
                Cmd::Move(Point::new(c(t), c(t)))
            );
        }
        assert_eq!(c(240.33203125).to_string(), "#F0.55");
        assert_eq!(c(-0.25).to_string(), "#FFFFFF.C");
    }

    #[test]
    fn commands_and_selection() {
        let s = "!806 550S4|807 185!807 185[807 157 786 135";
        let cmds = parse(s).unwrap();
        assert_eq!(
            cmds,
            vec![
                Cmd::Move(Point::new(c(806.0), c(550.0))),
                Cmd::Select(4),
                Cmd::Line(Point::new(c(807.0), c(185.0))),
                Cmd::Move(Point::new(c(807.0), c(185.0))),
                Cmd::Curve(
                    Point::new(c(807.0), c(157.0)),
                    Point::new(c(786.0), c(135.0))
                ),
            ]
        );
        assert_eq!(write(&cmds), s);
        let segs: Vec<_> = segments(&cmds).collect();
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[0].from, Point::new(c(806.0), c(550.0)));
        assert_eq!(segs[1].ctrl, Some(Point::new(c(807.0), c(157.0))));
    }

    #[test]
    fn alternate_spellings_and_whitespace() {
        let a = parse("\r\n!30 144/30 75!30 75]1 2 3 4\n").unwrap();
        assert_eq!(write(&a), "!30 144|30 75!30 75[1 2 3 4");
    }

    #[test]
    fn errors() {
        assert!(parse("!1").is_err());
        assert!(parse("x1 2").is_err());
        assert!(parse("!#G 1").is_err());
        assert_eq!(parse("").unwrap(), vec![]);
    }

    #[test]
    fn every_fixed_value_round_trips() {
        for v in (i32::MIN..i32::MAX).step_by(0x7_FFF1) {
            let s = Coord(v).to_string();
            let back = parse(&format!("!{s} 0")).unwrap();
            assert_eq!(
                back[0],
                Cmd::Move(Point::new(Coord(v), Coord(0))),
                "{v} {s}"
            );
        }
    }
}
