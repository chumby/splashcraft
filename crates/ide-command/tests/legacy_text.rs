//! Text edits against legacy 5.5: attributes over a range
//! of characters, replacing and inserting characters. We apply the same edit to the field in `pre`
//! and compare the runs (characters and attributes as written) with legacy 5.5's. Also: the
//! attributes legacy 5.5 writes for a new field from the Text tool.

use ide_command::text;

mod common;
use common::text::{cases, field, runs};

#[test]
fn edits_as_legacy() {
    for (name, (ops, pre, post)) in cases() {
        // These two make their field after the snapshot.
        if name == "tx_lines" || name == "tx_click" {
            continue;
        }
        let mut t = field(&pre);
        for op in &ops {
            let a = op.as_array().unwrap();
            let n = |i: usize| a[i].as_u64().unwrap() as usize;
            t = match a[0].as_str().unwrap() {
                "textrange" => {
                    let (k, v) = (a[3].as_str().unwrap(), a[4].clone());
                    text::set_attrs(&t, n(1), n(2), &|x| match k {
                        "fillColor" => x.fill_color = v.as_str().map(str::to_owned),
                        "size" => x.size = v.as_f64(),
                        _ => panic!("{k}"),
                    })
                }
                "textstr" => {
                    let len = text::chars(&t).len();
                    text::replace(&t, 0, len, a[1].as_str().unwrap())
                }
                "textinsert" => text::replace(&t, n(1), n(2), a[3].as_str().unwrap()),
                "text" => continue,
                o => panic!("{o}"),
            };
        }
        assert_eq!(runs(&t), runs(&field(&post)), "{name}");
    }
}

/// A new field's attributes from the Text tool's settings, as legacy 5.5 writes them (its Text tool
/// on 2026-11-09: Times Regular 12, right-aligned, toolbar fill #FFCC00).
#[test]
fn new_attrs_as_legacy() {
    let (_, _, post) = &cases()["tx_click"];
    let want = runs(&field(post));
    let mut a = ide_model::element::TextAttrs {
        face: Some("Times-Roman".into()),
        size: Some(12.0),
        fill_color: Some("#FFCC00".into()),
        alignment: Some("right".into()),
        auto_kern: Some(true),
        line_spacing: Some(2.0),
        letter_spacing: Some(0.0),
        ..Default::default()
    };
    text::normalize(&mut a, &text::Field::default());
    let r = text::runs(
        &[
            ('H', a.clone()),
            ('e', a.clone()),
            ('l', a.clone()),
            ('l', a.clone()),
            ('o', a),
        ],
        &Default::default(),
    );
    let t = ide_model::Text {
        text_runs: Some(r),
        ..Default::default()
    };
    assert_eq!(runs(&t), want);
    // Line breaks are CR.
    let (_, _, post) = &cases()["tx_lines"];
    assert_eq!(
        text::chars(&field(post))
            .iter()
            .filter(|c| c.0 == '\r')
            .count(),
        2
    );
}
