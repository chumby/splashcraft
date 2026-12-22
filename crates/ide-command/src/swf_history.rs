//! Properties ▸ Document ▸ SWF HISTORY, as legacy 5.5 keeps it: every Publish, Test Movie and
//! Export Movie adds the SWF's size and time, newest first, the newest [`KEPT`] kept.
//! DOMDocument.xml holds them after `<PrinterSettings>`: `<publishHistory><PublishItem
//! publishSize="670" publishTime="1796236425"/>…</publishHistory>` (bytes, Unix seconds). A SWF
//! published with Publish Settings' Permit debugging adds `publishDebug="true"`, and the panel
//! shows DEBUG after its time. Adding and clearing are not History steps.

use ide_model::Document;
use ide_xfl::xml::{Element, Node};

/// How many entries legacy 5.5 keeps.
pub const KEPT: usize = 20;

/// How many the panel shows (the newest); Log is enabled when there are more.
pub const SHOWN: usize = 3;

const LIST: &str = "publishHistory";

/// One publish: the SWF's size in bytes and when (Unix seconds).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub size: u64,
    pub time: i64,
    /// Published with Permit debugging (the panel's DEBUG).
    pub debug: bool,
}

/// The document's history, newest first.
pub fn entries(doc: &Document) -> Vec<Entry> {
    doc.dom
        .extra
        .children
        .iter()
        .find_map(|(_, n)| match n {
            Node::Element(e) if e.name == LIST => Some(e),
            _ => None,
        })
        .map(|l| {
            l.elements()
                .filter(|e| e.name == "PublishItem")
                .map(|e| Entry {
                    size: e
                        .attr("publishSize")
                        .and_then(|v| v.trim().parse().ok())
                        .unwrap_or(0),
                    time: e
                        .attr("publishTime")
                        .and_then(|v| v.trim().parse().ok())
                        .unwrap_or(0),
                    debug: e.attr("publishDebug") == Some("true"),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Replaces the history with `list` (newest first; empty removes it).
pub fn set(doc: &mut Document, list: &[Entry]) {
    let children = &mut doc.dom.extra.children;
    let at = children
        .iter()
        .position(|(_, n)| matches!(n, Node::Element(e) if e.name == LIST));
    let old = at.map(|k| children.remove(k));
    if list.is_empty() {
        return;
    }
    let mut l = Element::new(LIST);
    for e in list.iter().take(KEPT) {
        let mut it = Element::new("PublishItem");
        it.set_attr("publishSize", e.size.to_string());
        it.set_attr("publishTime", e.time.to_string());
        if e.debug {
            it.set_attr("publishDebug", "true");
        }
        l.children.push(Node::Element(it));
    }
    match (old, at) {
        (Some((key, _)), Some(k)) => children.insert(k, (key, Node::Element(l))),
        _ => {
            // After <PrinterSettings> (its source position: placed after it), else last.
            let printer = children
                .iter()
                .position(|(_, n)| matches!(n, Node::Element(e) if e.name == "PrinterSettings"));
            match printer {
                Some(k) => {
                    let key = children[k].0;
                    children.insert(k + 1, (key, Node::Element(l)));
                }
                None => {
                    let key = children
                        .iter()
                        .map(|(i, _)| *i + 1)
                        .max()
                        .unwrap_or(0)
                        .max(10_000);
                    children.push((key, Node::Element(l)));
                }
            }
        }
    }
}

/// A publish of `size` bytes at `time` (Unix seconds) added as the newest entry, marked DEBUG
/// when the document's Publish Settings permit debugging.
pub fn add(doc: &mut Document, size: u64, time: i64) {
    use crate::publish_settings as ps;
    let debug = doc
        .publish_settings
        .as_ref()
        .is_some_and(|x| ps::get_or(x, ps::SWF, "DebuggingPermitted", "0").trim() == "1");
    let mut list = entries(doc);
    list.insert(0, Entry { size, time, debug });
    list.truncate(KEPT);
    set(doc, &list);
}

/// SWF HISTORY's Clear.
pub fn clear(doc: &mut Document) {
    set(doc, &[]);
}

/// A size as the panel and Log show it: `696 B`, `195.1 KB`, `2.8 MB` (1024-based).
pub fn size_text(bytes: u64) -> String {
    let (n, unit) = size_parts(bytes);
    format!("{n} {unit}")
}

fn size_parts(bytes: u64) -> (String, &'static str) {
    const K: f64 = 1024.0;
    if bytes < 1024 {
        (bytes.to_string(), "B")
    } else if (bytes as f64) < K * K {
        (format!("{:.1}", bytes as f64 / K), "KB")
    } else {
        (format!("{:.1}", bytes as f64 / (K * K)), "MB")
    }
}

/// Whether entry `i` grew by more than half on the one before it (the panel's warning icon,
/// "SWF size increased over 50%").
pub fn grew(list: &[Entry], i: usize) -> bool {
    match (list.get(i), list.get(i + 1)) {
        (Some(a), Some(b)) => a.size as f64 > b.size as f64 * 1.5,
        _ => false,
    }
}

/// Log's text for the Output panel; `when` gives an entry's local date (`12/2/26`) and time
/// (`10:36 AM`).
pub fn log_text(list: &[Entry], when: impl Fn(i64) -> (String, String)) -> String {
    let mut out = String::from(
        "SWF History Log\n---------------\n\nEntry      Size         Date       Time\n\
         -----      ----         ----       ----\n",
    );
    for (i, e) in list.iter().enumerate() {
        let (n, unit) = size_parts(e.size);
        let (date, time) = when(e.time);
        out.push_str(&format!(
            "{:>5}{n:>7} {unit:<2}      {date}   {time}   \n",
            i + 1
        ));
    }
    out.push('\n');
    out
}

/// Unix seconds of an XMP time (`2026-12-02T10:33:32-08:00`, or `…Z`).
pub fn unix_of_xmp(t: &str) -> Option<i64> {
    let (date, rest) = t.split_once('T')?;
    let mut d = date.split('-').map(|v| v.parse::<i64>());
    let (y, m, day) = (d.next()?.ok()?, d.next()?.ok()?, d.next()?.ok()?);
    let (clock, offset) = match rest.find(['+', '-', 'Z']) {
        Some(k) => rest.split_at(k),
        None => (rest, ""),
    };
    let mut c = clock.split(':').map(|v| v.parse::<f64>());
    let (h, mi) = (c.next()?.ok()?, c.next()?.ok()?);
    let s = c.next().and_then(Result::ok).unwrap_or(0.0);
    let off = match offset.as_bytes().first() {
        Some(&sign @ (b'+' | b'-')) => {
            let (oh, om) = offset[1..].split_once(':').unwrap_or((&offset[1..], "0"));
            let v = oh.parse::<i64>().ok()? * 3600 + om.parse::<i64>().ok()? * 60;
            if sign == b'-' { -v } else { v }
        }
        _ => 0,
    };
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + (h as i64) * 3600 + (mi as i64) * 60 + s as i64 - off)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_as_the_legacy_shows_them() {
        assert_eq!(size_text(696), "696 B");
        assert_eq!(size_text(199_754), "195.1 KB");
        assert_eq!(size_text(2_912_349), "2.8 MB");
    }

    #[test]
    fn keeps_twenty_newest_first_after_printer_settings() {
        let mut doc = Document::new_blank("a");
        for k in 0..25 {
            add(&mut doc, 600 + k, 1_796_236_425 + k as i64);
        }
        let l = entries(&doc);
        assert_eq!(l.len(), KEPT);
        assert_eq!(l[0].size, 624);
        assert_eq!(l[19].size, 605);
        assert!(grew(
            &[
                Entry {
                    size: 151,
                    time: 0,
                    debug: false
                },
                Entry {
                    size: 100,
                    time: 0,
                    debug: false
                }
            ],
            0
        ));
        assert!(!grew(
            &[
                Entry {
                    size: 150,
                    time: 0,
                    debug: false
                },
                Entry {
                    size: 100,
                    time: 0,
                    debug: false
                }
            ],
            0
        ));
        clear(&mut doc);
        assert!(entries(&doc).is_empty());
    }

    #[test]
    fn xmp_times() {
        // 2026-12-02 10:33:45 PST = 18:33:45 UTC.
        assert_eq!(
            unix_of_xmp("2026-12-02T10:33:45-08:00"),
            Some(1_796_236_425)
        );
        assert_eq!(unix_of_xmp("2026-12-02T18:33:45Z"), Some(1_796_236_425));
    }

    /// Permit debugging marks the entry, written as legacy 5.5 writes it (`<PublishItem
    /// publishSize="563" publishTime="…" publishDebug="true"/>`).
    #[test]
    fn debug_publishes_are_marked() {
        use crate::publish_settings as ps;
        let mut doc = Document::new_blank("t");
        let mut x = ps::new_document("t");
        add(&mut doc, 528, 1796866002);
        ps::set(&mut x, ps::SWF, "DebuggingPermitted", "1");
        doc.publish_settings = Some(x);
        add(&mut doc, 563, 1796866183);
        let list = entries(&doc);
        assert_eq!(
            list.iter().map(|e| (e.size, e.debug)).collect::<Vec<_>>(),
            [(563, true), (528, false)]
        );
        let xml = doc.dom.extra.children.iter().find_map(|(_, n)| match n {
            Node::Element(e) if e.name == LIST => Some(e.clone()),
            _ => None,
        });
        let first = xml.unwrap().elements().next().cloned().unwrap();
        assert_eq!(first.attr("publishDebug"), Some("true"));
    }
}
