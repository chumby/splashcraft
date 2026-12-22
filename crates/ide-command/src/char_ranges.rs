//! The Font Embedding dialog's character ranges, built in: the numbers and names documents and
//! legacy 5.5 use (`embedRanges`), their characters from Unicode's blocks and, for East Asian
//! scripts, the national standards fonts are made to (JIS X 0208, KS X 1001, Big5, GB 2312).
//! Legacy 5.5's own table (`FontEmbedding/UnicodeTable.xml`) is used instead where the user has it;
//! its Japanese is the same, some others differ in symbols and rare characters.

use crate::fonts::Range;
use encoding_rs::{BIG5, EUC_KR, Encoding, GBK, SHIFT_JIS};
use std::collections::BTreeSet;

/// The ranges, in the dialog's order ("All" first).
pub fn built_in() -> &'static std::sync::Arc<Vec<Range>> {
    static R: std::sync::OnceLock<std::sync::Arc<Vec<Range>>> = std::sync::OnceLock::new();
    R.get_or_init(|| std::sync::Arc::new(make()))
}

type Set = BTreeSet<u32>;

/// The characters of a two-byte encoding's rows `lead` and cells `trail`.
fn rows(e: &'static Encoding, lead: (u8, u8), trail: (u8, u8)) -> Set {
    let mut out = Set::new();
    for a in lead.0..=lead.1 {
        for b in trail.0..=trail.1 {
            if let Some(s) = e.decode_without_bom_handling_and_without_replacement(&[a, b]) {
                out.extend(s.chars().map(u32::from));
            }
        }
    }
    // (Private use: a company's own.)
    out.retain(|c| *c > 0x7F && !(0xE000..=0xF8FF).contains(c));
    out
}

fn set(spans: &[(u32, u32)]) -> Set {
    spans.iter().flat_map(|&(a, b)| a..=b).collect()
}

fn make() -> Vec<Range> {
    const ASCII: (u32, u32) = (0x00, 0x7F);
    const CJK_PUNCTUATION: (u32, u32) = (0x3000, 0x303F);
    const FULL_WIDTH: (u32, u32) = (0xFF01, 0xFF60);
    const HALF_KANA: (u32, u32) = (0xFF61, 0xFF9F);
    // General Punctuation, Currency Symbols, Letterlike Symbols and Number Forms, which come
    // with the European scripts.
    const SIGNS: [(u32, u32); 3] = [(0x2000, 0x206F), (0x20A0, 0x20CF), (0x2100, 0x2183)];
    let european = |own: &[(u32, u32)]| set(&[own, &SIGNS].concat());
    let with = |mut a: Set, b: &[(u32, u32)]| {
        a.extend(set(b));
        a
    };
    let kanji_1 = with(
        [
            rows(SHIFT_JIS, (0x81, 0x81), (0x40, 0xFC)),
            // JIS rows 16 to 47.
            rows(SHIFT_JIS, (0x88, 0x98), (0x40, 0xFC))
                .into_iter()
                .filter(|&c| kanji_level_1(c))
                .collect(),
        ]
        .concat_sets(),
        &[(0xFF10, 0xFF19), (0xFF21, 0xFF3A), (0xFF41, 0xFF5A)],
    );
    let japanese = with(
        [
            rows(SHIFT_JIS, (0x81, 0x9F), (0x40, 0xFC)),
            rows(SHIFT_JIS, (0xE0, 0xFC), (0x40, 0xFC)),
        ]
        .concat_sets(),
        &[ASCII, HALF_KANA],
    );
    let mut korean = rows(EUC_KR, (0xA1, 0xC8), (0xA1, 0xFE));
    // Its rows of Japanese kana aren't Korean text's.
    korean.retain(|c| !(0x3041..=0x30FF).contains(c));
    let korean = with(korean, &[ASCII, CJK_PUNCTUATION]);
    let big5_1 = with(
        rows(BIG5, (0xA4, 0xC6), (0x40, 0xFE))
            .into_iter()
            .filter(|c| (0x4E00..=0x9FFF).contains(c))
            .chain(rows(BIG5, (0xA1, 0xA1), (0x40, 0xFE)))
            .collect(),
        &[
            (0x28, 0x29),
            (0x85, 0x85),
            (0xB7, 0xB7),
            (0x2010, 0x201E),
            (0x2024, 0x2026),
            (0x3000, 0x301E),
        ],
    );
    let big5 = with(
        rows(BIG5, (0x87, 0xFE), (0x40, 0xFE)),
        &[ASCII, (0x20AC, 0x20AC)],
    );
    let gb2312 = with(
        rows(GBK, (0xB0, 0xF7), (0xA1, 0xFE))
            .into_iter()
            .chain(rows(GBK, (0xA1, 0xA3), (0xA1, 0xFE)))
            .collect(),
        &[CJK_PUNCTUATION, (0xB7, 0xB7), (0x2014, 0x2014)],
    );
    let mut out = vec![
        (1, "Uppercase [A..Z]", set(&[(0x20, 0x20), (0x41, 0x5A)])),
        (2, "Lowercase [a..z]", set(&[(0x20, 0x20), (0x61, 0x7A)])),
        (3, "Numerals [0..9]", set(&[(0x2E, 0x2E), (0x30, 0x39)])),
        (
            4,
            "Punctuation [!@#%...]",
            // ASCII's, and Windows' Western code page's.
            with(
                set(&[(0x20, 0x2F), (0x3A, 0x40), (0x5B, 0x60), (0x7B, 0x7E)]),
                &[
                    (0x02C6, 0x02C6),
                    (0x02DC, 0x02DC),
                    (0x2013, 0x2014),
                    (0x2018, 0x201A),
                    (0x201C, 0x201E),
                    (0x2020, 0x2022),
                    (0x2026, 0x2026),
                    (0x2030, 0x2030),
                    (0x2039, 0x203A),
                    (0x20AC, 0x20AC),
                    (0x2122, 0x2122),
                ],
            ),
        ),
        (5, "Basic Latin", set(&[(0x20, 0x7E)])),
        (
            6,
            "Japanese Kana",
            set(&[CJK_PUNCTUATION, (0x3041, 0x30FF), HALF_KANA]),
        ),
        (7, "Japanese Kanji - Level 1", kanji_1),
        (8, "Japanese (All)", japanese),
        (9, "Korean Basic Hangul", korean),
        (
            10,
            "Korean Hangul (All)",
            set(&[
                (0x20, 0x7E),
                (0x1100, 0x11F9),
                CJK_PUNCTUATION,
                (0x3131, 0x318E),
                (0x327F, 0x327F),
                (0xAC00, 0xD7A3),
                FULL_WIDTH,
            ]),
        ),
        (11, "Traditional Chinese - Level 1", big5_1),
        (12, "Traditional Chinese (All)", big5),
        (13, "Simplified Chinese - Level 1", gb2312),
        (
            14,
            "Chinese (All)",
            set(&[
                (0xB7, 0xB7),
                (0x2014, 0x2014),
                (0x2018, 0x2019),
                (0x201C, 0x201D),
                (0x2026, 0x2026),
                CJK_PUNCTUATION,
                (0x3105, 0x312C),
                (0x31A0, 0x31BF),
                (0x4E00, 0x9FAF),
                (0xF900, 0xFAFF),
                FULL_WIDTH,
                (0xFFE5, 0xFFE5),
            ]),
        ),
        (15, "Thai", set(&[(0x0E01, 0x0E5B)])),
        (16, "Devanagari", set(&[(0x0900, 0x097F)])),
        (17, "Latin I", european(&[(0x20, 0x20), (0xA1, 0xFF)])),
        (18, "Latin Extended A", european(&[(0x0100, 0x01FF)])),
        (19, "Latin Extended B", european(&[(0x0180, 0x024F)])),
        (20, "Latin Extended Add'l", european(&[(0x1E00, 0x1EFF)])),
        (21, "Greek", european(&[(0x0374, 0x03F2), (0x1F00, 0x1FFE)])),
        (22, "Cyrillic", european(&[(0x0400, 0x04CE)])),
        (23, "Armenian", set(&[(0x0530, 0x058F), (0xFB13, 0xFB17)])),
        (
            24,
            "Arabic",
            set(&[(0x0600, 0x06FF), (0xFB50, 0xFDFF), (0xFE70, 0xFEFF)]),
        ),
        (
            25,
            "Hebrew",
            european(&[(0x05B0, 0x05FF), (0xFB1D, 0xFB4F)]),
        ),
        (
            26,
            "GB18030",
            // Its ideographs and the scripts of China's minorities: Uyghur and the other
            // Arabic ones, Tibetan, Mongolian, Yi and Hangul.
            set(&[
                (0x060C, 0x06FE),
                (0x0F00, 0x0FCF),
                (0x1800, 0x18A9),
                (0x3400, 0x4DBF),
                (0x4E00, 0xD7FF),
                (0xFB56, 0xFBFF),
                (0xFE89, 0xFEFC),
                (0x20000, 0x2A6D6),
            ]),
        ),
    ];
    // (Private use too: symbol fonts have their characters there.)
    let mut all = set(&[ASCII, (0xA1, 0x0251), (0xE000, 0xF8FF)]);
    for (_, _, s) in &out {
        all.extend(s);
    }
    out.insert(0, (9999, "All", all));
    out.into_iter()
        .map(|(id, name, s)| Range {
            id,
            name: name.into(),
            spans: spans(&s),
        })
        .collect()
}

/// Whether a kanji is of JIS X 0208's first level: rows 16 to 47, which Shift_JIS has from 88 9F
/// to 98 72.
fn kanji_level_1(c: u32) -> bool {
    let Some(c) = char::from_u32(c) else {
        return false;
    };
    let mut buf = [0; 4];
    let (b, _, bad) = SHIFT_JIS.encode(c.encode_utf8(&mut buf));
    !bad && matches!(b[..], [a, b] if (0x889F..=0x9872).contains(&(u32::from(a) << 8 | u32::from(b))))
}

fn spans(s: &Set) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for &c in s {
        match out.last_mut() {
            Some(l) if l.1 + 1 == c => l.1 = c,
            _ => out.push((c, c)),
        }
    }
    out
}

trait ConcatSets {
    fn concat_sets(self) -> Set;
}
impl<const N: usize> ConcatSets for [Set; N] {
    fn concat_sets(self) -> Set {
        self.into_iter().flatten().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(id: u32, s: &str) -> bool {
        let r = built_in().iter().find(|r| r.id == id).unwrap();
        s.chars().all(|c| r.contains(c as u32))
    }

    #[test]
    fn characters_of_each_script() {
        assert_eq!(built_in().len(), 27);
        for (id, s) in [
            (1, "AZ "),
            (4, "!@#%“”—€™"),
            (6, "あアー。"),
            (7, "日本語亜腕ＡＺ、"),
            (8, "日本語ｱ熙A弌"),
            (9, "한국어A가힝"),
            (10, "똠방각하"),
            (11, "一個學國，。"),
            (12, "個龘A"),
            (13, "一个学国啊座齄，。"),
            (14, "一個个"),
            (15, "ไทย"),
            (17, "éÿ€"),
            (18, "őŁ"),
            (21, "Ωά"),
            (22, "Жя"),
            (25, "שלום"),
            (26, "㐀中"),
            (9999, "Aéőあ日한个學ไשЖ"),
        ] {
            assert!(has(id, s), "{id} {s}");
        }
        assert!(!has(7, "弌") && !has(1, "a") && !has(11, "个"));
    }
}
