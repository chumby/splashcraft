//! The Brush's tips against legacy 5.5's: the dot a click makes with each tip at 16 px (320 twips),
//! and the width of a vertical drag, within 25 twips (its dots are drawn with curves a little
//! inside the tip).

use ide_geom::ops::{BrushShape as B, brush_tip};
use ide_geom::seg::PER_TWIP;

fn bbox(m: &ide_geom::Map) -> (i64, i64) {
    let k = PER_TWIP;
    let xs: Vec<i64> = m
        .edges
        .iter()
        .flat_map(|e| [e.seg.from.x, e.seg.to.x])
        .collect();
    let ys: Vec<i64> = m
        .edges
        .iter()
        .flat_map(|e| [e.seg.from.y, e.seg.to.y])
        .collect();
    (
        (xs.iter().max().unwrap() - xs.iter().min().unwrap()) / k,
        (ys.iter().max().unwrap() - ys.iter().min().unwrap()) / k,
    )
}

#[test]
fn tips_as_legacy() {
    // (tip, dot width, dot height): shapes16.fla.
    let dots = [
        (B::TallOval, 120, 310),
        (B::WideOval, 320, 132),
        (B::Square, 320, 320),
        (B::TallRect, 120, 320),
        (B::WideRect, 320, 120),
        (B::Slant1, 235, 315),
        (B::Slant2, 330, 315),
        (B::Slant3, 430, 315),
    ];
    for (tip, w, h) in dots {
        let dot = brush_tip(&[(2000.0, 2000.0)], 320.0, tip, 1);
        let (dw, dh) = bbox(&dot);
        assert!(
            (dw - w).abs() <= 25 && (dh - h).abs() <= 25,
            "{tip:?} dot {dw}x{dh}, legacy {w}x{h}"
        );
        let pts: Vec<(f64, f64)> = (0..=20)
            .map(|i| (2000.0, 2000.0 + 50.0 * i as f64))
            .collect();
        let drag = brush_tip(&pts, 320.0, tip, 1);
        assert!(drag.check().is_empty(), "{tip:?}");
        let (vw, vh) = bbox(&drag);
        assert!(
            (vw - w).abs() <= 25 && (vh - 1000 - h).abs() <= 25,
            "{tip:?} drag {vw}x{vh}"
        );
    }
    // A diagonal drag sweeps the hulls of neighbouring tips into one area.
    let pts: Vec<(f64, f64)> = (0..=20)
        .map(|i| (2000.0 + 40.0 * i as f64, 2000.0 + 25.0 * i as f64))
        .collect();
    for tip in B::ALL {
        let m = brush_tip(&pts, 320.0, tip, 1);
        assert!(!m.edges.is_empty() && m.check().is_empty(), "{tip:?}");
        // No edges left inside the area.
        assert!(
            m.edges.iter().all(|e| (e.fill0 == 0) != (e.fill1 == 0)),
            "{tip:?}"
        );
    }
}
