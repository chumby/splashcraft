//! The Brush's and Eraser's modes, on a red (1), black-stroked (1) square with a stroke
//! (fill 2) across it.

use ide_geom::Map;
use ide_geom::ops::{BrushMode, EraseMode, brush, draw, erase_mode, fill_at, paint_brush, rect};
use ide_geom::seg::PER_TWIP;
use ide_geom::select::{pick, piece};

const K: f64 = PER_TWIP as f64;

/// The square 0–2000 twips, and a 200-twip-wide stroke across it at y = 1000.
fn setup() -> (Map, Vec<(f64, f64)>) {
    (
        rect(0, 0, 2000, 2000, 1, 1),
        vec![(-1000.0, 1000.0), (3000.0, 1000.0)],
    )
}

/// The fill at (x, y) twips.
fn fill(m: &Map, x: f64, y: f64) -> u32 {
    fill_at(m, &m.faces(), (x * K, y * K))
}

/// Whether a stroked edge passes within a twip of (x, y) twips.
fn stroked(m: &Map, x: f64, y: f64) -> bool {
    m.edges.iter().any(|e| {
        e.stroke != 0
            && (0..=64).any(|i| {
                let p = e.seg.eval(f64::from(i) / 64.0);
                (p.0 - x * K).hypot(p.1 - y * K) <= 40.0 * K
            })
    })
}

fn valid(m: &Map) {
    assert!(m.check().is_empty(), "{:?}", m.check());
}

/// The square with its right half blue (3), and its red half picked as the selection.
fn two_halves() -> (Map, Map) {
    let m = draw(
        &rect(0, 0, 2000, 2000, 1, 1),
        &rect(1000, 0, 2000, 2000, 3, 0),
    );
    let part = pick(&m, (500.0 * K, 1000.0 * K), 4.0 * K).unwrap();
    let sel = piece(&m, &part);
    (m, sel)
}

fn painted(mode: BrushMode, start: (f64, f64), sel: Option<&Map>) -> Map {
    let (mut m, pts) = setup();
    if sel.is_some() {
        m = two_halves().0;
    }
    let area = brush(&pts, 200.0, 1);
    let out = paint_brush(&m, &area, 2, mode, (start.0 * K, start.1 * K), sel);
    valid(&out);
    out
}

fn erased(mode: EraseMode, start: (f64, f64), sel: Option<&Map>) -> Map {
    let (mut m, pts) = setup();
    if sel.is_some() {
        m = two_halves().0;
    }
    let out = erase_mode(
        &m,
        &pts,
        200.0,
        ide_geom::ops::BrushShape::Round,
        mode,
        (start.0 * K, start.1 * K),
        sel,
    );
    valid(&out);
    out
}

#[test]
fn brush_modes() {
    let m = painted(BrushMode::Normal, (-1000.0, 1000.0), None);
    assert_eq!((fill(&m, 1000.0, 1000.0), fill(&m, -500.0, 1000.0)), (2, 2));
    assert!(!stroked(&m, 0.0, 1000.0) && stroked(&m, 0.0, 500.0));

    let m = painted(BrushMode::Fills, (-1000.0, 1000.0), None);
    assert_eq!((fill(&m, 1000.0, 1000.0), fill(&m, -500.0, 1000.0)), (2, 2));
    assert!(stroked(&m, 0.0, 1000.0));

    let m = painted(BrushMode::Behind, (-1000.0, 1000.0), None);
    assert_eq!((fill(&m, 1000.0, 1000.0), fill(&m, -500.0, 1000.0)), (1, 2));
    assert!(stroked(&m, 0.0, 1000.0));

    let m = painted(BrushMode::Inside, (1000.0, 1000.0), None);
    assert_eq!((fill(&m, 1000.0, 1000.0), fill(&m, -500.0, 1000.0)), (2, 0));
    assert_eq!(fill(&m, 1000.0, 500.0), 1);
    let m = painted(BrushMode::Inside, (-1000.0, 1000.0), None);
    assert_eq!((fill(&m, 1000.0, 1000.0), fill(&m, -500.0, 1000.0)), (1, 2));

    // Paint Selection: only inside the selected fill (the square's left half).
    let sel = two_halves().1;
    let m = painted(BrushMode::Selection, (-1000.0, 1000.0), Some(&sel));
    assert_eq!(
        (
            fill(&m, 500.0, 1000.0),
            fill(&m, 1500.0, 1000.0),
            fill(&m, -500.0, 1000.0)
        ),
        (2, 3, 0)
    );
    let m = painted(BrushMode::Selection, (-1000.0, 1000.0), None);
    assert_eq!(fill(&m, 1000.0, 1000.0), 1);
}

#[test]
fn eraser_modes() {
    let m = erased(EraseMode::Normal, (-1000.0, 1000.0), None);
    assert_eq!(fill(&m, 1000.0, 1000.0), 0);
    assert!(!stroked(&m, 0.0, 1000.0));

    let m = erased(EraseMode::Fills, (-1000.0, 1000.0), None);
    assert_eq!((fill(&m, 1000.0, 1000.0), fill(&m, 1000.0, 500.0)), (0, 1));
    assert!(stroked(&m, 0.0, 1000.0));

    let m = erased(EraseMode::Lines, (-1000.0, 1000.0), None);
    assert_eq!(fill(&m, 1000.0, 1000.0), 1);
    assert!(!stroked(&m, 0.0, 1000.0) && !stroked(&m, 2000.0, 1000.0));
    assert!(stroked(&m, 0.0, 500.0));

    let m = erased(EraseMode::Inside, (1000.0, 1000.0), None);
    assert_eq!((fill(&m, 1000.0, 1000.0), fill(&m, 1000.0, 500.0)), (0, 1));
    assert!(stroked(&m, 0.0, 1000.0));
    // Starting outside any fill erases nothing.
    let m = erased(EraseMode::Inside, (-1000.0, 1000.0), None);
    assert_eq!(fill(&m, 1000.0, 1000.0), 1);

    let sel = two_halves().1;
    let m = erased(EraseMode::SelectedFills, (-1000.0, 1000.0), Some(&sel));
    assert_eq!((fill(&m, 500.0, 1000.0), fill(&m, 1500.0, 1000.0)), (0, 3));
    assert!(stroked(&m, 0.0, 1000.0));
}

/// The Lasso: a loop around the square's right half (crossing itself on the way back) selects
/// what is inside; moving it cuts along the loop (cuts unstroked, the square's own strokes
/// inside go with it).
#[test]
fn lasso_cuts_and_moves() {
    use ide_geom::ops::lasso_region;
    use ide_geom::select::{Part, delete, move_part};
    let (m, _) = setup();
    let loop_pts = [
        (1000.0, -500.0),
        (2500.0, -500.0),
        (2500.0, 2500.0),
        (1000.0, 2500.0),
        (1000.0, -500.0),
    ];
    let region = lasso_region(&loop_pts, 1);
    valid(&region);
    let part = Part::within(&m, region.clone()).unwrap();
    // Nothing inside: no part.
    assert!(
        Part::within(
            &m,
            lasso_region(&[(3000.0, 0.0), (4000.0, 0.0), (4000.0, 900.0)], 1)
        )
        .is_none()
    );
    let rest = delete(&m, &part);
    valid(&rest);
    assert_eq!(
        (fill(&rest, 500.0, 1000.0), fill(&rest, 1500.0, 1000.0)),
        (1, 0)
    );
    assert!(stroked(&rest, 0.0, 1000.0) && !stroked(&rest, 2000.0, 1000.0));
    assert!(!stroked(&rest, 1000.0, 1000.0));
    // 150 px right: the right half lands at 4000–5000 twips.
    let moved = move_part(&m, &part, 150.0, 0.0);
    valid(&moved);
    assert_eq!(
        (
            fill(&moved, 500.0, 1000.0),
            fill(&moved, 1500.0, 1000.0),
            fill(&moved, 4500.0, 1000.0)
        ),
        (1, 0, 1)
    );
    assert!(stroked(&moved, 5000.0, 1000.0) && !stroked(&moved, 4000.0, 1000.0));
    // A figure-eight lasso: both loops are inside.
    let eight = lasso_region(
        &[
            (500.0, 500.0),
            (1500.0, 1500.0),
            (1500.0, 500.0),
            (500.0, 1500.0),
        ],
        1,
    );
    valid(&eight);
    assert_eq!(
        (
            fill(&eight, 1400.0, 1000.0),
            fill(&eight, 600.0, 1000.0),
            fill(&eight, 1000.0, 600.0)
        ),
        (1, 1, 0)
    );
}
