//! Tests of `stage.rs`.

use super::*;
use crate::session::Tool;

/// Bounds (pixels) of a drawn map.
fn bounds(m: &ide_geom::Map) -> (f64, f64, f64, f64) {
    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
    let mut b = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for e in &m.edges {
        for p in [e.seg.from, e.seg.to] {
            let (x, y) = (p.x as f64 / k, p.y as f64 / k);
            b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
        }
    }
    b
}

/// As legacy 5.5: Option from the centre, Shift squares on the larger side, both
/// together a centred square; the Line from its middle.
#[test]
fn center_and_square() {
    let o = ide_command::primitive::Options::default();
    let d = |tool, a, b, shift, center| {
        bounds(&drawn_shape(tool, a, b, shift, center, (5, None), &o).unwrap())
    };
    // Element 0: Option-drag from (66,154) by (30,10).
    assert_eq!(
        d(Tool::Rectangle, (66.0, 154.0), (96.0, 164.0), false, true),
        (36.0, 144.0, 96.0, 164.0)
    );
    // Element 1: Shift+Option from (186,154) by (30,10): 60 × 60 centred.
    assert_eq!(
        d(Tool::Rectangle, (186.0, 154.0), (216.0, 164.0), true, true),
        (156.0, 124.0, 216.0, 184.0)
    );
    // Element 2: Shift from (286,139) by (40,10): 40 × 40.
    assert_eq!(
        d(Tool::Rectangle, (286.0, 139.0), (326.0, 149.0), true, false),
        (286.0, 139.0, 326.0, 179.0)
    );
    // Elements 6 and 7: the Oval and the primitive from the centre.
    assert_eq!(
        d(Tool::Oval, (186.0, 269.0), (216.0, 276.0), false, true),
        (156.0, 262.0, 216.0, 276.0)
    );
    assert_eq!(
        d(
            Tool::RectanglePrimitive,
            (56.0, 269.0),
            (86.0, 276.0),
            false,
            true
        ),
        (26.0, 262.0, 86.0, 276.0)
    );
    // The Line from its middle.
    assert_eq!(
        d(Tool::Line, (326.0, 269.0), (356.0, 269.0), false, true),
        (296.0, 269.0, 356.0, 269.0)
    );
}

/// The Rectangle tool with a corner radius draws the primitive's outline (rounded or
/// cut in); without one, the plain rectangle.
#[test]
fn rounded_rectangle_tool() {
    let mut o = ide_command::primitive::Options::default();
    let plain = drawn_shape(
        Tool::Rectangle,
        (0.0, 0.0),
        (80.0, 30.0),
        false,
        false,
        (5, None),
        &o,
    )
    .unwrap();
    assert_eq!(plain.edges.len(), 4);
    o.radii = [-3.0; 4];
    let cut = drawn_shape(
        Tool::Rectangle,
        (0.0, 0.0),
        (80.0, 30.0),
        false,
        false,
        (5, None),
        &o,
    )
    .unwrap();
    assert_eq!(cut.edges.len(), 8);
    assert!(
        cut.edges
            .iter()
            .all(|e| e.fill0 + e.fill1 == 1 && e.stroke == 1)
    );
    assert_eq!(bounds(&cut), (0.0, 0.0, 80.0, 30.0));
}
