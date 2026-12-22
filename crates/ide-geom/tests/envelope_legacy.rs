//! Free Transform ▸ Envelope against legacy 5.5: a box 100.300 × 130.230 with grid lines, its
//! envelope's handles dragged; points of the saved results compared with where the Coons patch puts
//! them (legacy 5.5's own output drifts by up to 0.8 px, so within 0.6 px here).

use ide_geom::ops::{Envelope, canonical, envelope, envelope_at, envelope_move, envelope_of, rect};

const B: (f64, f64, f64, f64) = (100.0, 130.0, 300.0, 230.0);

fn at(env: &Envelope, x: f64, y: f64) -> (f64, f64) {
    envelope_at(env, (x - B.0) / (B.2 - B.0), (y - B.1) / (B.3 - B.1))
}

fn near(p: (f64, f64), q: (f64, f64)) {
    assert!((p.0 - q.0).hypot(p.1 - q.1) < 0.6, "{p:?} vs {q:?}");
}

/// Anchor `i` (0 top left, clockwise) moved by `d`, its tangent handles with it.
fn move_anchor(env: &mut Envelope, i: usize, d: (f64, f64)) {
    *env = envelope_move(env, i, d);
}

#[test]
fn an_anchor_moves_the_grid_in_proportion() {
    // env1.fla: bottom middle to (200, 269.25).
    let mut env = envelope_of(B);
    move_anchor(&mut env, 5, (0.0, 39.25));
    near(at(&env, 150.0, 180.0), (150.0, 189.9));
    near(at(&env, 200.0, 180.0), (200.0, 199.75));
    near(at(&env, 200.0, 230.0), (200.0, 269.25));
}

#[test]
fn a_tangent_bulges_a_side_and_the_grid_across_the_box() {
    // env4.fla: the top-right corner's downward handle from (300, 146.7) to (330, 146.7).
    let mut env = envelope_of(B);
    env[2][1].0 += 30.0;
    near(at(&env, 300.0, 155.0), (310.9, 155.05));
    near(at(&env, 275.0, 155.0), (284.55, 155.05));
    near(at(&env, 250.0, 155.0), (258.1, 155.05));
    near(at(&env, 225.0, 155.0), (231.8, 155.0));
}

#[test]
fn a_corner_pulls_the_centre_back() {
    // env3.fla: bottom-right corner by (19.4, 19.4).
    let mut env = envelope_of(B);
    move_anchor(&mut env, 4, (19.4, 19.4));
    near(at(&env, 200.0, 180.0), (195.1, 175.1));
    near(at(&env, 250.0, 180.0), (247.45, 177.5));
    near(at(&env, 250.0, 230.0), (259.6, 239.6));
    near(at(&env, 300.0, 230.0), (319.4, 249.4));
}

#[test]
fn an_untouched_envelope_changes_nothing() {
    let m = rect(2000, 2600, 6000, 4600, 1, 1);
    assert_eq!(canonical(&envelope(&m, B, &envelope_of(B))), canonical(&m));
}

#[test]
fn bulged_lines_become_curves() {
    let m = rect(2000, 2600, 6000, 4600, 1, 0);
    let mut env = envelope_of(B);
    env[2][1].0 += 30.0;
    let out = envelope(&m, B, &env);
    assert!(out.edges.iter().any(|e| e.seg.ctrl.is_some()));
    assert!(out.check().is_empty(), "{:?}", out.check());
}

/// The probes' box with its outline and grid lines at `xs` and `ys` (pixels).
fn grid(xs: &[i64], ys: &[i64]) -> ide_geom::Map {
    use ide_geom::ops::{draw, line};
    let mut m = rect(2000, 2600, 6000, 4600, 1, 1);
    for &x in xs {
        m = draw(&m, &line(x * 20, 2600, x * 20, 4600, 1));
    }
    for &y in ys {
        m = draw(&m, &line(2000, y * 20, 6000, y * 20, 1));
    }
    m
}

/// The curved edges' ends (pixels, rounded), each pair in order.
fn curved(m: &ide_geom::Map) -> Vec<((i64, i64), (i64, i64))> {
    let px = |p: ide_geom::Pt| {
        let (x, y) = p.f();
        let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
        ((x / k).round() as i64, (y / k).round() as i64)
    };
    let mut out: Vec<_> = m
        .edges
        .iter()
        .filter(|e| e.seg.ctrl.is_some())
        .map(|e| {
            let (a, b) = (px(e.seg.from), px(e.seg.to));
            (a.min(b), a.max(b))
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Which lines legacy 5.5 curves: those covering a whole segment of the outline, and those spanning
/// a segment's range inside the box next to a side whose tangent was pulled; the rest stay lines
/// between their moved ends.
#[test]
fn which_lines_curve() {
    let tangent = |env: &mut Envelope| env[2][1].0 += 30.0;
    let corner = |env: &mut Envelope| move_anchor(env, 4, (19.4, 19.4));
    let bottom = |env: &mut Envelope| move_anchor(env, 5, (0.0, 39.25));
    type Case<'a> = (
        &'a str,
        Vec<i64>,
        Vec<i64>,
        &'a dyn Fn(&mut Envelope),
        usize,
    );
    // (probe, grid x, grid y, the move, curved runs: each curved line becomes 2 quadratics).
    let cases: Vec<Case> = vec![
        ("env1", vec![150, 200, 250], vec![180], &bottom, 0),
        // The right side's upper half and x = 250 above the middle.
        ("env2", vec![150, 200, 250], vec![180], &tangent, 2),
        // The right side's lower half.
        ("env3", vec![150, 200, 250], vec![180], &corner, 1),
        // The right side's upper half and x = 225, 250, 275 above the middle.
        (
            "env4",
            vec![125, 150, 175, 200, 225, 250, 275],
            vec![180],
            &tangent,
            4,
        ),
        ("tangent", vec![175, 250], vec![155, 205], &tangent, 0),
        ("corner", vec![175, 250], vec![155, 205], &corner, 0),
        // A plain rectangle: its right side split at the middle, the upper half bent.
        ("plain-tangent", vec![], vec![], &tangent, 1),
        // The right side's lower half and the bottom's right half; the top stays whole.
        ("plain-corner", vec![], vec![], &corner, 2),
    ];
    for (name, xs, ys, mv, lines) in cases {
        let mut env = envelope_of(B);
        mv(&mut env);
        let out = envelope(&grid(&xs, &ys), B, &env);
        assert!(out.check().is_empty(), "{name}: {:?}", out.check());
        // A curved line comes out as quadratics end to end: count where they start from a
        // line's original ends (the quadratics' joints are in between).
        let quads = out.edges.iter().filter(|e| e.seg.ctrl.is_some()).count();
        assert_eq!(quads > 0, lines > 0, "{name}: {:?}", curved(&out));
        if lines > 0 {
            assert!(
                quads >= 2 * lines && quads <= 8 * lines,
                "{name}: {quads} quadratics"
            );
        }
    }
}
