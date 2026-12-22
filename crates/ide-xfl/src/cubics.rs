//! The `cubics` attribute of `<Edge>`: the cubic Bézier source of edges legacy 5.5 drew from cubics
//! (the Pen, the Brush, Optimize), which its Subselection tool edits. The `edges` themselves hold
//! the quadratic approximation; legacy 5.5 rebuilds the cubics from the edges when there are none,
//! so they can be dropped at the cost of the original handles.
//!
//! Grammar, as found in the corpus (17,114 records in the AS3 documents):
//!
//! ```text
//! record  = "!" x " " y "(" [x "," y] ";" cubic { piece } ")" [x "," y] ";"
//! cubic   = x "," y " " x "," y " " x "," y      (first control, second control, end)
//! piece   = ("q" | "Q" | "p") point { " " point } (point = x " " y)
//! ```
//!
//! - The cubic runs from the record's start point (`!x y`) through two control points to its
//!   end.
//! - The pieces trace the quadratics standing in for it in `edges`: `q` before an on-curve
//!   point, `Q` before a control point, `p` before points joined by lines (`q` followed by two
//!   points also joins them by a line).
//! - The optional points after `(` and `)` are always the start and the end point (in every
//!   corpus record). What they flag is unknown (not corners: they appear at smooth and sharp
//!   joints alike), so they are kept as read.
//!
//! [`write()`] gives back the corpus's spelling.

use crate::edges::Coord;
use std::fmt::Write as _;

/// A point in 1/256 twip.
pub type P = (Coord, Coord);

/// One piece token of a record's trace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// `q`, `Q` or `p`.
    pub kind: char,
    pub points: Vec<P>,
}

/// One `!…;` record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub start: P,
    /// The point after `(` (always the start point in the corpus).
    pub start_mark: Option<P>,
    /// The cubic's points after the start: first control, second control, end.
    pub cubic: Vec<P>,
    pub pieces: Vec<Piece>,
    /// The point after `)` (always the end point in the corpus).
    pub end_mark: Option<P>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError(pub String);

fn coord(t: &str) -> Result<Coord, ParseError> {
    let bad = || ParseError(format!("bad number {t:?}"));
    if let Some(h) = t.strip_prefix('#') {
        let (int, frac) = h.split_once('.').unwrap_or((h, ""));
        let i = u32::from_str_radix(int, 16).map_err(|_| bad())?;
        let f = match frac.len() {
            0 => 0,
            1 => u32::from_str_radix(frac, 16).map_err(|_| bad())? << 4,
            _ => u32::from_str_radix(frac, 16).map_err(|_| bad())?,
        };
        // 24.8 two's complement.
        Ok(Coord(((i << 8) | f) as i32))
    } else {
        let v: f64 = t.parse().map_err(|_| bad())?;
        Ok(Coord::from_twips(v))
    }
}

fn pair(t: &str) -> Result<P, ParseError> {
    let (x, y) = t
        .split_once(',')
        .ok_or_else(|| ParseError(format!("bad point {t:?}")))?;
    Ok((coord(x.trim())?, coord(y.trim())?))
}

/// Parses a `cubics` attribute.
pub fn parse(s: &str) -> Result<Vec<Record>, ParseError> {
    let mut out = Vec::new();
    for rec in s.split('!').skip(1) {
        let rec = rec.trim();
        let rec = rec.strip_suffix(';').unwrap_or(rec).trim_end();
        let (head, rest) = rec
            .split_once('(')
            .ok_or_else(|| ParseError(format!("no '(' in {rec:?}")))?;
        let mut hs = head.split_whitespace();
        let (Some(x), Some(y), None) = (hs.next(), hs.next(), hs.next()) else {
            return Err(ParseError(format!("bad start {head:?}")));
        };
        let start = (coord(x)?, coord(y)?);
        let (mark, rest) = rest
            .split_once(';')
            .ok_or_else(|| ParseError(format!("no ';' in {rec:?}")))?;
        let start_mark = if mark.trim().is_empty() {
            None
        } else {
            Some(pair(mark.trim())?)
        };
        let (body, end) = rest
            .rsplit_once(')')
            .ok_or_else(|| ParseError(format!("no ')' in {rec:?}")))?;
        let end_mark = if end.trim().is_empty() {
            None
        } else {
            Some(pair(end.trim())?)
        };
        // The cubic, then the pieces from the first letter on.
        let at = body.find(['q', 'Q', 'p']).unwrap_or(body.len());
        let cubic = body[..at]
            .split_whitespace()
            .map(pair)
            .collect::<Result<Vec<_>, _>>()?;
        let mut pieces = Vec::new();
        let mut tail = &body[at..];
        while let Some(kind) = tail.chars().next() {
            let next = tail[1..]
                .find(['q', 'Q', 'p'])
                .map_or(tail.len(), |i| i + 1);
            let nums: Vec<&str> = tail[1..next].split_whitespace().collect();
            if !nums.len().is_multiple_of(2) {
                return Err(ParseError(format!(
                    "odd coordinates in {:?}",
                    &tail[..next]
                )));
            }
            let points = nums
                .chunks(2)
                .map(|c| Ok((coord(c[0])?, coord(c[1])?)))
                .collect::<Result<Vec<_>, ParseError>>()?;
            pieces.push(Piece { kind, points });
            tail = &tail[next..];
        }
        out.push(Record {
            start,
            start_mark,
            cubic,
            pieces,
            end_mark,
        });
    }
    Ok(out)
}

/// Writes records in legacy 5.5's spelling.
pub fn write(records: &[Record]) -> String {
    let mut s = String::new();
    for r in records {
        let _ = write!(s, "!{} {}(", r.start.0, r.start.1);
        if let Some(m) = r.start_mark {
            let _ = write!(s, "{},{}", m.0, m.1);
        }
        s.push(';');
        for (i, p) in r.cubic.iter().enumerate() {
            if i > 0 {
                s.push(' ');
            }
            let _ = write!(s, "{},{}", p.0, p.1);
        }
        for pc in &r.pieces {
            s.push(pc.kind);
            for (i, p) in pc.points.iter().enumerate() {
                if i > 0 {
                    s.push(' ');
                }
                let _ = write!(s, "{} {}", p.0, p.1);
            }
        }
        s.push(')');
        if let Some(m) = r.end_mark {
            let _ = write!(s, "{},{}", m.0, m.1);
        }
        s.push(';');
    }
    s
}

impl Record {
    /// Every point mapped by `f` (moving or transforming the shape).
    pub fn map(&self, f: impl Fn(P) -> P) -> Record {
        Record {
            start: f(self.start),
            start_mark: self.start_mark.map(&f),
            cubic: self.cubic.iter().map(|&p| f(p)).collect(),
            pieces: self
                .pieces
                .iter()
                .map(|pc| Piece {
                    kind: pc.kind,
                    points: pc.points.iter().map(|&p| f(p)).collect(),
                })
                .collect(),
            end_mark: self.end_mark.map(&f),
        }
    }

    /// The quadratic pieces the trace describes, as (from, control, to); lines have no
    /// control point.
    pub fn quads(&self) -> Vec<(P, Option<P>, P)> {
        let mut out = Vec::new();
        let mut last: Option<P> = None;
        let mut ctrl: Option<P> = None;
        for pc in &self.pieces {
            for &p in &pc.points {
                if pc.kind == 'Q' {
                    ctrl = Some(p);
                    continue;
                }
                if let Some(a) = last
                    && a != p
                {
                    out.push((a, ctrl, p));
                }
                ctrl = None;
                last = Some(p);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_legacy_records() {
        for s in [
            "!153 0(;153,0 0,84 0,84q153 0 0 84);",
            "!153 167(;138,144 130,115 130,84q153 167Q130 132q130 84);",
            "!427 538(427,538;429,554 427,567 421,576q427 538Q430 562q421 576)421,576;",
            "!3314 2397(;3314,2397 0,2397 0,2397p3314 2397 0 2397)0,2397;",
            "!4400 3144(;4400,3144 4300,3096 4200,2998q4400 3144Q4375 3132q4338 3108Q4263 3059q4200 2998);",
        ] {
            let r = parse(s).unwrap();
            assert_eq!(write(&r), s);
        }
        let r = parse("!4400 3144(;4400,3144 4300,3096 4200,2998q4400 3144Q4375 3132q4338 3108Q4263 3059q4200 2998);").unwrap();
        let q = r[0].quads();
        assert_eq!(q.len(), 2);
        let t = |x: f64, y: f64| (Coord::from_twips(x), Coord::from_twips(y));
        assert_eq!(
            q[0],
            (
                t(4400.0, 3144.0),
                Some(t(4375.0, 3132.0)),
                t(4338.0, 3108.0)
            )
        );
        let line = parse("!3314 2397(;3314,2397 0,2397 0,2397p3314 2397 0 2397)0,2397;").unwrap();
        assert_eq!(
            line[0].quads(),
            vec![(t(3314.0, 2397.0), None, t(0.0, 2397.0))]
        );
    }
}
