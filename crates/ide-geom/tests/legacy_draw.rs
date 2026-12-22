//! Merge drawing against legacy 5.5: each scenario was drawn by legacy 5.5 through JSFL; the
//! expected edges are what it saved. Compared as sets
//! (order and direction aside). Styles: fill 1 red, 2 blue; stroke 1 black, 2 green.

use ide_geom::ops::{canonical, draw, line, oval, rect};
use ide_geom::{Edge, Map, Pt, Seg};
use ide_xfl::edges;

/// Edge records as legacy 5.5 saved them: (fill0, fill1, stroke, edge string).
fn legacy(records: &[(u32, u32, u32, &str)]) -> Map {
    let mut out = Vec::new();
    for &(f0, f1, st, s) in records {
        let cmds = edges::parse(s).unwrap();
        for g in edges::segments(&cmds) {
            let p = |q: edges::Point| Pt::new(i64::from(q.x.0), i64::from(q.y.0));
            out.push(Edge {
                seg: Seg {
                    from: p(g.from),
                    ctrl: g.ctrl.map(p),
                    to: p(g.to),
                },
                fill0: f0,
                fill1: f1,
                stroke: st,
            });
        }
    }
    Map { edges: out }
}

fn steps(maps: &[Map]) -> Map {
    maps.iter().fold(Map::default(), |m, n| draw(&m, n))
}

fn same(ours: &Map, theirs: &Map) {
    assert_eq!(
        canonical(ours),
        canonical(theirs),
        "\nours:   {:?}",
        ours.edges
    );
    assert!(ours.check().is_empty(), "{:?}", ours.check());
}

#[test]
fn single_line() {
    same(
        &steps(&[line(200, 200, 2200, 1200, 1)]),
        &legacy(&[(0, 0, 1, "!200 200|2200 1200")]),
    );
}

#[test]
fn rect_and_oval() {
    same(
        &steps(&[rect(0, 0, 2000, 2000, 1, 1)]),
        &legacy(&[(
            0,
            1,
            1,
            "!2000 0|2000 2000!2000 2000|0 2000!0 2000|0 0!0 0|2000 0",
        )]),
    );
    same(
        &steps(&[oval(0, 0, 2000, 1200, 1, 1)]),
        &legacy(&[(
            0,
            1,
            1,
            "!2000 600[2000 849 1707 1024!1707 1024[1414 1200 1000 1200!1000 1200[586 1200 293 1024!293 1024[0 849 0 600!0 600[0 351 293 175!293 175[586 0 1000 0!1000 0[1414 0 1707 175!1707 175[2000 351 2000 600",
        )]),
    );
}

#[test]
fn overlap_cuts_what_is_under() {
    same(
        &steps(&[
            rect(0, 0, 2000, 2000, 1, 0),
            rect(1000, 1000, 3000, 3000, 2, 0),
        ]),
        &legacy(&[
            (
                0,
                2,
                0,
                "!2000 1000|3000 1000!3000 1000|3000 3000!3000 3000|1000 3000!1000 3000|1000 2000",
            ),
            (
                0,
                1,
                0,
                "!1000 2000|0 2000!0 2000|0 0!0 0|2000 0!2000 0|2000 1000",
            ),
            (1, 2, 0, "!1000 2000|1000 1000!1000 1000|2000 1000"),
        ]),
    );
}

#[test]
fn stroked_overlap() {
    same(
        &steps(&[
            rect(0, 0, 2000, 2000, 1, 1),
            rect(1000, 1000, 3000, 3000, 2, 2),
        ]),
        &legacy(&[
            (
                0,
                2,
                2,
                "!2000 1000|3000 1000!3000 1000|3000 3000!3000 3000|1000 3000!1000 3000|1000 2000",
            ),
            (
                0,
                1,
                1,
                "!1000 2000|0 2000!0 2000|0 0!0 0|2000 0!2000 0|2000 1000",
            ),
            (1, 2, 2, "!1000 2000|1000 1000!1000 1000|2000 1000"),
        ]),
    );
}

#[test]
fn same_colour_merges() {
    same(
        &steps(&[
            rect(0, 0, 2000, 2000, 1, 0),
            rect(1000, 1000, 3000, 3000, 1, 0),
        ]),
        &legacy(&[(
            0,
            1,
            0,
            "!3000 1000|3000 3000!3000 3000|1000 3000!1000 3000|1000 2000!1000 2000|0 2000!0 2000|0 0!0 0|2000 0!2000 0|2000 1000!2000 1000|3000 1000",
        )]),
    );
}

#[test]
fn line_across_a_fill() {
    same(
        &steps(&[
            rect(0, 0, 2000, 2000, 1, 0),
            line(-400, 1000, 2400, 1000, 1),
        ]),
        &legacy(&[
            (0, 0, 1, "!2000 1000|2400 1000"),
            (0, 1, 0, "!0 1000|0 0!0 0|2000 0!2000 0|2000 1000"),
            (1, 1, 1, "!0 1000|2000 1000"),
            (
                0,
                1,
                0,
                "!2000 1000|2000 2000!2000 2000|0 2000!0 2000|0 1000",
            ),
            (0, 0, 1, "!0 1000|-400 1000"),
        ]),
    );
}

#[test]
fn crossing_lines() {
    same(
        &steps(&[line(0, 0, 2000, 2000, 1), line(0, 2000, 2000, 0, 1)]),
        &legacy(&[(
            0,
            0,
            1,
            "!0 0|1000 1000!1000 1000|2000 0!0 2000|1000 1000!1000 1000|2000 2000",
        )]),
    );
}

#[test]
fn nested() {
    same(
        &steps(&[
            rect(0, 0, 2000, 2000, 1, 0),
            rect(500, 500, 1500, 1500, 2, 0),
        ]),
        &legacy(&[
            (
                1,
                2,
                0,
                "!1500 500|1500 1500!1500 1500|500 1500!500 1500|500 500!500 500|1500 500",
            ),
            (
                0,
                1,
                0,
                "!2000 0|2000 2000!2000 2000|0 2000!0 2000|0 0!0 0|2000 0",
            ),
        ]),
    );
}

#[test]
fn oval_on_rect() {
    same(
        &steps(&[
            rect(0, 0, 2000, 2000, 1, 0),
            oval(1000, 1000, 3000, 3000, 2, 0),
        ]),
        &legacy(&[
            (
                0,
                2,
                0,
                "!2000 1000[2414 1000 2707 1293!2707 1293[3000 1586 3000 2000!3000 2000[3000 2414 2707 2707!2707 2707[2414 3000 2000 3000!2000 3000[1586 3000 1293 2707!1293 2707[1000 2414 1000 2000",
            ),
            (
                0,
                1,
                0,
                "!1000 2000|0 2000!0 2000|0 0!0 0|2000 0!2000 0|2000 1000",
            ),
            (
                1,
                2,
                0,
                "!1000 2000[1000 1586 1293 1293!1293 1293[1586 1000 2000 1000",
            ),
        ]),
    );
}

/// Selection-tool picks are at pixel points; the map is in 1/256 twip.
fn px(x: f64, y: f64) -> (f64, f64) {
    (x * 20.0 * 256.0, y * 20.0 * 256.0)
}

const REACH: f64 = 4.0 * 20.0 * 256.0;

fn stroked_rect() -> Map {
    steps(&[rect(0, 0, 2000, 2000, 1, 1)])
}

#[test]
fn delete_a_fill_keeps_its_stroke() {
    use ide_geom::select::{delete, pick};
    let m = stroked_rect();
    let p = pick(&m, px(50.0, 50.0), REACH).unwrap();
    same(
        &delete(&m, &p),
        &legacy(&[(
            0,
            0,
            1,
            "!2000 0|2000 2000!2000 2000|0 2000!0 2000|0 0!0 0|2000 0",
        )]),
    );
}

#[test]
fn a_click_on_a_stroke_takes_corner_to_corner() {
    use ide_geom::select::{delete, pick};
    let m = stroked_rect();
    let p = pick(&m, px(100.0, 50.0), REACH).unwrap();
    assert_eq!(p.strokes.len(), 1);
    same(
        &delete(&m, &p),
        &legacy(&[
            (0, 1, 1, "!2000 2000|0 2000!0 2000|0 0!0 0|2000 0"),
            (0, 1, 0, "!2000 0|2000 2000"),
        ]),
    );
}

#[test]
fn a_double_click_takes_the_fill_and_its_strokes() {
    use ide_geom::select::{delete, pick_all};
    let m = steps(&[
        rect(0, 0, 2000, 2000, 1, 1),
        rect(4000, 0, 6000, 2000, 1, 1),
    ]);
    let p = pick_all(&m, px(50.0, 50.0), REACH).unwrap();
    same(
        &delete(&m, &p),
        &legacy(&[(
            0,
            1,
            1,
            "!6000 0|6000 2000!6000 2000|4000 2000!4000 2000|4000 0!4000 0|6000 0",
        )]),
    );
}

#[test]
fn delete_half_a_fill() {
    use ide_geom::select::{delete, pick};
    let m = steps(&[
        rect(0, 0, 2000, 2000, 1, 0),
        line(-400, 1000, 2400, 1000, 1),
    ]);
    let p = pick(&m, px(50.0, 25.0), REACH).unwrap();
    same(
        &delete(&m, &p),
        &legacy(&[
            (0, 0, 1, "!2000 1000|2400 1000"),
            (0, 1, 1, "!0 1000|2000 1000"),
            (
                0,
                1,
                0,
                "!2000 1000|2000 2000!2000 2000|0 2000!0 2000|0 1000",
            ),
            (0, 0, 1, "!0 1000|-400 1000"),
        ]),
    );
}

#[test]
fn moving_a_fill_out_leaves_a_hole() {
    use ide_geom::select::{move_part, pick};
    let m = steps(&[
        rect(0, 0, 4000, 4000, 1, 0),
        rect(1000, 1000, 3000, 3000, 2, 0),
    ]);
    let p = pick(&m, px(100.0, 100.0), REACH).unwrap();
    // Legacy 5.5 leaves the moved fill floating (a matrix of tx = 200 px over its old edges);
    // dropped where nothing is, it is those edges 4000 twips to the right.
    same(
        &move_part(&m, &p, 200.0, 0.0),
        &legacy(&[
            (
                1,
                0,
                0,
                "!3000 1000|3000 3000!3000 3000|1000 3000!1000 3000|1000 1000!1000 1000|3000 1000",
            ),
            (
                0,
                1,
                0,
                "!4000 0|4000 4000!4000 4000|0 4000!0 4000|0 0!0 0|4000 0",
            ),
            (
                0,
                2,
                0,
                "!5000 1000|7000 1000!7000 1000|7000 3000!7000 3000|5000 3000!5000 3000|5000 1000",
            ),
        ]),
    );
}

#[test]
fn drawing_objects_do_not_merge() {
    // Object Drawing: each shape is its own normalized map.
    same(
        &steps(&[rect(200, 400, 2200, 1400, 1, 1)]),
        &legacy(&[(
            0,
            1,
            1,
            "!2200 1400|200 1400!200 1400|200 400!200 400|2200 400!2200 400|2200 1400",
        )]),
    );
}

/// Moves dropped (deselected) in legacy 5.5 merge like newly drawn shapes.
#[test]
fn moves_merge_where_they_land() {
    use ide_geom::select::{move_part, pick};
    let m = steps(&[
        rect(0, 0, 2000, 2000, 1, 0),
        rect(4000, 0, 6000, 2000, 2, 0),
    ]);
    let p = pick(&m, px(50.0, 50.0), REACH).unwrap();
    same(
        &move_part(&m, &p, 150.0, 50.0),
        &legacy(&[
            (
                0,
                2,
                0,
                "!4000 1000|4000 0!4000 0|6000 0!6000 0|6000 2000!6000 2000|5000 2000",
            ),
            (
                0,
                1,
                0,
                "!5000 2000|5000 3000!5000 3000|3000 3000!3000 3000|3000 1000!3000 1000|4000 1000",
            ),
            (2, 1, 0, "!4000 1000|5000 1000!5000 1000|5000 2000"),
        ]),
    );
    let m = steps(&[
        rect(0, 0, 2000, 2000, 1, 1),
        rect(4000, 0, 6000, 2000, 2, 0),
    ]);
    let p = pick(&m, px(250.0, 50.0), REACH).unwrap();
    same(
        &move_part(&m, &p, -150.0, 50.0),
        &legacy(&[
            (
                0,
                2,
                0,
                "!2000 1000|3000 1000!3000 1000|3000 3000!3000 3000|1000 3000!1000 3000|1000 2000",
            ),
            (
                0,
                1,
                1,
                "!1000 2000|0 2000!0 2000|0 0!0 0|2000 0!2000 0|2000 1000",
            ),
            (1, 2, 0, "!1000 2000|1000 1000!1000 1000|2000 1000"),
        ]),
    );
    let m = steps(&[
        rect(0, 0, 4000, 4000, 1, 0),
        rect(1000, 1000, 3000, 3000, 2, 0),
    ]);
    let p = pick(&m, px(100.0, 100.0), REACH).unwrap();
    same(
        &move_part(&m, &p, 200.0, 0.0),
        &legacy(&[
            (
                0,
                2,
                0,
                "!7000 3000|5000 3000!5000 3000|5000 1000!5000 1000|7000 1000!7000 1000|7000 3000",
            ),
            (
                1,
                0,
                0,
                "!3000 1000|3000 3000!3000 3000|1000 3000!1000 3000|1000 1000!1000 1000|3000 1000",
            ),
            (
                0,
                1,
                0,
                "!4000 0|4000 4000!4000 4000|0 4000!0 4000|0 0!0 0|4000 0",
            ),
        ]),
    );
}

/// Subselection: a vertex moved, as legacy 5.5 moves it with `vertex.setLocation`: the edges ending
/// there follow, control points stay, and an outline pulled across itself is split where it crosses
/// and fills both lobes.
#[test]
fn moving_vertices_like_legacy() {
    use ide_geom::select::move_vertex;
    let t = |x: i64, y: i64| Pt::twips(x, y);
    // v_rect: a corner moved out.
    let m = stroked_rect();
    same(
        &move_vertex(&m, t(2000, 0), t(2600, -400)),
        &legacy(&[(
            0,
            1,
            1,
            "!0 0|2600 -400!2600 -400|2000 2000!2000 2000|0 2000!0 2000|0 0",
        )]),
    );
    // v_oval: the right point moved further right; the curves' control points stay.
    let m = steps(&[oval(0, 0, 2000, 1200, 1, 1)]);
    same(
        &move_vertex(&m, t(2000, 600), t(2600, 600)),
        &legacy(&[(
            0,
            1,
            1,
            "!1707 1024[1414 1200 1000 1200!1000 1200[586 1200 293 1024!293 1024[0 849 0 600!0 600[0 351 293 175!293 175[586 0 1000 0!1000 0[1414 0 1707 175!1707 175[2000 351 2600 600!2600 600[2000 849 1707 1024",
        )]),
    );
    // v_line: a stroke's end.
    let m = steps(&[line(0, 0, 2000, 1000, 1)]);
    same(
        &move_vertex(&m, t(2000, 1000), t(2400, 1600)),
        &legacy(&[(0, 0, 1, "!0 0|2400 1600")]),
    );
    // v_cross: a corner pulled across the opposite side: split where it crosses, both lobes of the
    // bow tie filled. Legacy 5.5 keeps each piece's old fill side, which leaves the small lobe's
    // fills on its outside (an inconsistent map that renders filled by winding); ours has the same
    // edges with the fills where the planar-map rules put them.
    let m = stroked_rect();
    let r = move_vertex(&m, t(2000, 2000), t(-600, 1000));
    let theirs = legacy(&[
        (0, 1, 1, "!0 769|0 0!0 0|2000 0!2000 0|0 769"),
        (1, 0, 1, "!0 769|0 2000!0 2000|-600 1000!-600 1000|0 769"),
    ]);
    let segs = |m: &Map| {
        let mut v: Vec<Seg> = m
            .edges
            .iter()
            .map(|e| {
                if e.seg.from <= e.seg.to {
                    e.seg
                } else {
                    e.seg.reversed()
                }
            })
            .collect();
        v.sort_by_key(|s| (s.from, s.to));
        v
    };
    assert_eq!(segs(&r), segs(&theirs));
    assert!(r.check().is_empty(), "{:?}", r.check());
    let f = r.faces();
    let at = |x: f64, y: f64| ide_geom::ops::fill_at(&r, &f, (x * 256.0, y * 256.0));
    assert_eq!(
        (at(-200.0, 1000.0), at(500.0, 300.0), at(500.0, 1500.0)),
        (1, 1, 0)
    );
    // v_two: a vertex where two fills meet.
    let m = steps(&[
        rect(0, 0, 2000, 2000, 1, 0),
        rect(1000, 1000, 3000, 3000, 2, 0),
    ]);
    same(
        &move_vertex(&m, t(2000, 1000), t(2400, 600)),
        &legacy(&[
            (
                0,
                1,
                0,
                "!1000 2000|0 2000!0 2000|0 0!0 0|2000 0!2000 0|2400 600",
            ),
            (
                0,
                2,
                0,
                "!2400 600|3000 1000!3000 1000|3000 3000!3000 3000|1000 3000!1000 3000|1000 2000",
            ),
            (1, 2, 0, "!1000 2000|1000 1000!1000 1000|2400 600"),
        ]),
    );
}

/// PolyStar: pentagons drawn with legacy 5.5's PolyStar tool, dragged from the centre to the right
/// and upwards.
#[test]
fn polystar_like_legacy() {
    use ide_geom::ops::polystar;
    let a = polystar((2300.0, 2980.0), (3500.0, 2980.0), 5, None, 1, 1);
    // (The second was dragged from 314.95 px: the mouse maps to the stage in sub-pixels.)
    let b = polystar((6299.0, 3380.0), (6299.0, 2180.0), 5, None, 1, 1);
    let m = steps(&[a, b]);
    same(
        &m,
        &legacy(&[(
            0,
            1,
            1,
            "!7004 4350|5593 4350!5593 4350|5157 3009!5157 3009|6299 2180!6299 2180|7440 3009!7440 3009|7004 4350!1329 2274|2670 1838!2670 1838|3500 2980!3500 2980|2670 4121!2670 4121|1329 3685!1329 3685|1329 2274",
        )]),
    );
    // A star: ten points, inner ones nearer the centre.
    let s = polystar((0.0, 0.0), (1000.0, 0.0), 5, Some(0.5), 1, 0);
    assert_eq!(s.edges.len(), 10);
    assert!(s.check().is_empty());
}

/// The Lasso (legacy 5.5's own, driven over VNC, job m4-gui-lasso): a loop around the right half of
/// a stroked square selects it, cut along the loop; dragged 100 px right it leaves the cuts
/// unstroked. (legacy 5.5 keeps the moved half floating, at tx 99.95 from the mouse, until
/// deselected; here it is moved by exactly 100 px and merged.)
#[test]
fn lasso_like_legacy() {
    use ide_geom::ops::{lasso_region, transform};
    use ide_geom::select::{Part, delete, move_part, piece};
    let m = steps(&[rect(2000, 3000, 4000, 5000, 1, 1)]);
    let lasso = [
        (3000.0, 2580.0),
        (4500.0, 2580.0),
        (4500.0, 5380.0),
        (3000.0, 5380.0),
        (3000.0, 2620.0),
    ];
    let part = Part::within(&m, lasso_region(&lasso, 1)).unwrap();
    same(
        &delete(&m, &part),
        &legacy(&[
            (
                0,
                1,
                1,
                "!3000 5000|2000 5000!2000 5000|2000 3000!2000 3000|3000 3000",
            ),
            (0, 1, 0, "!3000 3000|3000 5000"),
        ]),
    );
    let half = legacy(&[
        (
            0,
            1,
            1,
            "!3000 3000|4000 3000!4000 3000|4000 5000!4000 5000|3000 5000",
        ),
        (0, 1, 0, "!3000 5000|3000 3000"),
    ]);
    same(&piece(&m, &part), &half);
    let moved = move_part(&m, &part, 100.0, 0.0);
    let mut want = delete(&m, &part);
    want.edges
        .extend(transform(&half, [1.0, 0.0, 0.0, 1.0, 2000.0, 0.0]).edges);
    same(&moved, &want);
}

/// As [`same`], control points allowed to differ by up to `tol` (1/256 twip).
fn near(ours: &Map, theirs: &Map, tol: i64) {
    let (a, b) = (canonical(ours), canonical(theirs));
    let close = |p: Option<Pt>, q: Option<Pt>| match (p, q) {
        (Some(p), Some(q)) => (p.x - q.x).abs() <= tol && (p.y - q.y).abs() <= tol,
        (None, None) => true,
        _ => false,
    };
    assert!(
        a.len() == b.len()
            && a.iter().zip(&b).all(|(x, y)| {
                x.0.from == y.0.from
                    && x.0.to == y.0.to
                    && close(x.0.ctrl, y.0.ctrl)
                    && (x.1, x.2, x.3) == (y.1, y.2, y.3)
            }),
        "\nours:   {a:?}\nlegacy: {b:?}"
    );
    assert!(ours.check().is_empty(), "{:?}", ours.check());
}

/// Modify ▸ Shape ▸ Expand Fill (legacy 5.5's GUI, job m4-gui-shape; 10 px asked, the outline moves
/// 5 px): squares grown with round corners, one shrunk, an L (its inside corner stays sharp), and a
/// stroked square (the grown fill covers its stroke).
#[test]
fn expand_fill_like_legacy() {
    use ide_geom::ops::expand_fill;
    let grow = |m: &Map, inset: bool| expand_fill(&Map::default(), m, 200.0, inset);
    near(
        &grow(&rect(400, 2600, 1600, 3800, 1, 0), false),
        &legacy(&[(
            0,
            1,
            0,
            "!329.5 2529.5[#166.AF #9C4.1B 400 2500!400 2500|1600 2500!1600 2500[#669.51 #9C4.1B 1670.5 2529.5!1670.5 2529.5[#6A3.E5 #9FE.AF 1700 2600!1700 2600|1700 3800!1700 3800[#6A3.E5 #F01.51 1670.5 3870.5!1670.5 3870.5[#669.51 #F3B.E5 1600 3900!1600 3900|400 3900!400 3900[#166.AF #F3B.E5 329.5 3870.5!329.5 3870.5[#12C.1B #F01.51 300 3800!300 3800|300 2600!300 2600[#12C.1B #9FE.AF 329.5 2529.5",
        )]),
        2,
    );
    same(
        &grow(&rect(2400, 2600, 3600, 3800, 1, 0), true),
        &legacy(&[(
            0,
            1,
            0,
            "!3500 3700|2500 3700!2500 3700|2500 2700!2500 2700|3500 2700!3500 2700|3500 3700",
        )]),
    );
    let l = steps(&[
        rect(6600, 2600, 8600, 3200, 1, 0),
        rect(6600, 2600, 7200, 4600, 1, 0),
    ]);
    near(
        &grow(&l, false),
        &legacy(&[(
            0,
            1,
            0,
            "!6529.5 2529.5[#199E.AF #9C4.1B 6600 2500!6600 2500|8600 2500!8600 2500[#21C1.51 #9C4.1B 8670.5 2529.5!8670.5 2529.5[#21FB.E5 #9FE.AF 8700 2600!8700 2600|8700 3200!8700 3200[#21FB.E5 #CA9.51 8670.5 3270.5!8670.5 3270.5[#21C1.51 #CE3.E5 8600 3300!8600 3300|7300 3300!7300 3300|7300 4600!7300 4600[#1C83.E5 #1221.51 7270.5 4670.5!7270.5 4670.5[#1C49.51 #125B.E5 7200 4700!7200 4700|6600 4700!6600 4700[#199E.AF #125B.E5 6529.5 4670.5!6529.5 4670.5[#1964.1B #1221.51 6500 4600!6500 4600|6500 2600!6500 2600[#1964.1B #9FE.AF 6529.5 2529.5",
        )]),
        2,
    );
    // The stroked square: the stroke stays in the shape, the grown fill is drawn over it.
    let sq = rect(9200, 2600, 10400, 3800, 1, 1);
    let base = Map {
        edges: sq
            .edges
            .iter()
            .map(|e| ide_geom::Edge {
                fill0: 0,
                fill1: 0,
                ..*e
            })
            .collect(),
    };
    near(
        &expand_fill(&base, &rect(9200, 2600, 10400, 3800, 1, 0), 200.0, false),
        &legacy(&[(
            0,
            1,
            0,
            "!10500 2600|10500 3800!10500 3800[#2903.E5 #F01.51 10470.5 3870.5!10470.5 3870.5[#28C9.51 #F3B.E5 10400 3900!10400 3900|9200 3900!9200 3900[#23C6.AF #F3B.E5 9129.5 3870.5!9129.5 3870.5[#238C.1B #F01.51 9100 3800!9100 3800|9100 2600!9100 2600[#238C.1B #9FE.AF 9129.5 2529.5!9129.5 2529.5[#23C6.AF #9C4.1B 9200 2500!9200 2500|10400 2500!10400 2500[#28C9.51 #9C4.1B 10470.5 2529.5!10470.5 2529.5[#2903.E5 #9FE.AF 10500 2600",
        )]),
        2,
    );
}

/// Modify ▸ Shape ▸ Soften Fill Edges, 8 px in 4 steps (legacy 5.5's GUI, job m4-gui-shape): four
/// outlines a pixel apart, alphas 1, ¾, ½, ¼ outward; expanding they lie 1–4 px outside (round
/// corners), insetting 0–3 px inside (sharp corners). Fills: 1 solid, 2 alpha ¼, 3 alpha ½, 4 alpha
/// ¾.
#[test]
fn soften_fill_like_legacy() {
    use ide_geom::ops::soften_fill;
    let by_alpha = |_: u32, a: f64| match (a * 4.0).round() as i64 {
        3 => 4,
        2 => 3,
        _ => 2,
    };
    near(
        &soften_fill(
            &Map::default(),
            &rect(600, 2800, 1800, 4000, 1, 0),
            160.0,
            4,
            false,
            by_alpha,
        ),
        &legacy(&[
            (
                4,
                1,
                0,
                "!600 2780|1800 2780!1800 2780[#710.37 #ADC.12 1814 2786!1814 2786[#71B.EE #AE7.C9 1820 2800!1820 2800|1820 4000!1820 4000[#71B.EE #FA8.37 1814 4014!1814 4014[#710.37 #FB3.EE 1800 4020!1800 4020|600 4020!600 4020[#24F.C9 #FB3.EE 586 4014!586 4014[#244.12 #FA8.37 580 4000!580 4000|580 2800!580 2800[#244.12 #AE7.C9 586 2786!586 2786[#24F.C9 #ADC.12 600 2780",
            ),
            (
                3,
                4,
                0,
                "!600 2760|1800 2760!1800 2760[#718.AD #AC7.E4 1828.5 2771.5!1828.5 2771.5[#730.1B #ADF.52 1840 2800!1840 2800|1840 4000!1840 4000[#730.1B #FB0.AD 1828.5 4028.5!1828.5 4028.5[#718.AD #FC8.1B 1800 4040!1800 4040|600 4040!600 4040[#247.52 #FC8.1B 571.5 4028.5!571.5 4028.5[#22F.E4 #FB0.AD 560 4000!560 4000|560 2800!560 2800[#22F.E4 #ADF.52 571.5 2771.5!571.5 2771.5[#247.52 #AC7.E4 600 2760",
            ),
            (
                2,
                3,
                0,
                "!600 2740|1800 2740!1800 2740[#720.E4 #AB3.F7 1842.5 2757.5!1842.5 2757.5[#744.09 #AD7.1C 1860 2800!1860 2800|1860 4000!1860 4000[#744.09 #FB8.E4 1842.5 4042.5!1842.5 4042.5[#720.E4 #FDC.09 1800 4060!1800 4060|600 4060!600 4060[#23F.1C #FDC.09 557.5 4042.5!557.5 4042.5[#21B.F7 #FB8.E4 540 4000!540 4000|540 2800!540 2800[#21B.F7 #AD7.1C 557.5 2757.5!557.5 2757.5[#23F.1C #AB3.F7 600 2740",
            ),
            (
                0,
                2,
                0,
                "!600 2720|1800 2720!1800 2720[#729.1A #AA0.09 1856.5 2743.5!1856.5 2743.5[#757.F7 #ACE.E6 1880 2800!1880 2800|1880 4000!1880 4000[#757.F7 #FC1.1A 1856.5 4056.5!1856.5 4056.5[#729.1A #FEF.F7 1800 4080!1800 4080|600 4080!600 4080[#236.E6 #FEF.F7 543.5 4056.5!543.5 4056.5[#208.09 #FC1.1A 520 4000!520 4000|520 2800!520 2800[#208.09 #ACE.E6 543.5 2743.5!543.5 2743.5[#236.E6 #AA0.09 600 2720",
            ),
        ]),
        2,
    );
    same(
        &soften_fill(
            &Map::default(),
            &rect(3000, 2800, 4200, 4000, 1, 0),
            160.0,
            4,
            true,
            by_alpha,
        ),
        &legacy(&[
            (
                4,
                1,
                0,
                "!4140 3940|3060 3940!3060 3940|3060 2860!3060 2860|4140 2860!4140 2860|4140 3940",
            ),
            (
                0,
                2,
                0,
                "!4200 2800|4200 4000!4200 4000|3000 4000!3000 4000|3000 2800!3000 2800|4200 2800",
            ),
            (
                3,
                4,
                0,
                "!3040 3960|3040 2840!3040 2840|4160 2840!4160 2840|4160 3960!4160 3960|3040 3960",
            ),
            (
                2,
                3,
                0,
                "!3020 3980|3020 2820!3020 2820|4180 2820!4180 2820|4180 3980!4180 3980|3020 3980",
            ),
        ]),
    );
}

/// Legacy 5.5's cubic source records (`<Edge cubics>`) survive edits that leave their edges as they
/// were, and go with edits that change them.
#[test]
fn cubics_records_kept_while_their_edges_stand() {
    use ide_geom::xfl::{from_shape, store};
    let mut shape = ide_model::Shape::default();
    let mut list = ide_model::List::new("edges");
    list.push(ide_model::Edge {
        stroke_style: Some(1),
        edges: Some("!4400 3144[4375 3132 4338 3108!4338 3108[4263 3059 4200 2998".into()),
        ..Default::default()
    });
    let rec = "!4400 3144(;4400,3144 4300,3096 4200,2998q4400 3144Q4375 3132q4338 3108Q4263 3059q4200 2998);";
    list.push(ide_model::Edge {
        cubics: Some(rec.into()),
        ..Default::default()
    });
    shape.edges = Some(list);
    let cubics_of = |s: &ide_model::Shape| -> Vec<String> {
        s.edges
            .as_ref()
            .map(|l| l.iter().filter_map(|e| e.cubics.clone()).collect())
            .unwrap_or_default()
    };
    // Something drawn elsewhere: the record stays.
    let m = from_shape(&shape);
    let mut drawn = shape.clone();
    store(&mut drawn, &draw(&m, &rect(0, 0, 1000, 1000, 1, 0)));
    assert_eq!(cubics_of(&drawn), vec![rec.to_owned()]);
    // One of its curves moved: the record goes.
    let mut moved = shape.clone();
    let m2 = ide_geom::select::move_vertex(&m, Pt::twips(4200, 2998), Pt::twips(4100, 2900));
    store(&mut moved, &m2);
    assert!(cubics_of(&moved).is_empty());
}

/// Subselection on a Pen path (legacy 5.5's own tool over VNC, job m4-gui-cubic): the smooth anchor
/// at (160, 180) px dragged to (160, 210). Its handles move with it, and each of the two cubics
/// meeting there becomes two quadratics, the halves at t = ½ with their control points where the
/// halves' end tangents cross: legacy 5.5's records, exactly.
#[test]
fn cubic_anchor_drag_like_legacy() {
    use ide_geom::cubic::{Grab, edit, match_records};
    use ide_geom::pen::{Anchor, cubic_records, shape};
    let tw = |x: f64, y: f64| (x * 20.0, y * 20.0);
    let smooth = |p: (f64, f64), h: (f64, f64)| Anchor {
        p: tw(p.0, p.1),
        cout: Some(tw(h.0, h.1)),
        cin: Some(tw(2.0 * p.0 - h.0, 2.0 * p.1 - h.1)),
    };
    let corner = |p: (f64, f64)| Anchor::corner(tw(p.0, p.1));
    let a = [
        corner((60.0, 200.0)),
        smooth((160.0, 180.0), (200.0, 190.0)),
        smooth((220.0, 280.0), (180.0, 320.0)),
        corner((60.0, 300.0)),
    ];
    let m = shape(&a, true, 10.0, 1, 1);
    let segs = match_records(&m, &cubic_records(&a, true, 10.0));
    let (out, recs) = edit(
        &m,
        &segs,
        Grab::Anchor(Pt::twips(3200, 3600)),
        Pt::twips(3200, 4200),
    );
    assert!(out.check().is_empty(), "{:?}", out.check());
    let mut got: Vec<String> = recs
        .iter()
        .map(|r| ide_xfl::cubics::write(std::slice::from_ref(r)))
        .collect();
    got.sort();
    assert_eq!(
        got,
        [
            "!1200 4000(;1200,4000 2400,4000 3200,4200q1200 4000Q1500 4000q1900 4025Q2700 4075q3200 4200);",
            "!3200 4200(;4000,4400 5200,4800 4400,5600q3200 4200Q4050 4413q4400 4675Q4929 5071q4400 5600);",
        ]
    );
    // The edges are those pieces.
    for (f, c, t) in [
        ((1200, 4000), (1500, 4000), (1900, 4025)),
        ((1900, 4025), (2700, 4075), (3200, 4200)),
        ((3200, 4200), (4050, 4413), (4400, 4675)),
        ((4400, 4675), (4929, 5071), (4400, 5600)),
    ] {
        let s = Seg::quad(
            Pt::twips(f.0, f.1),
            Pt::twips(c.0, c.1),
            Pt::twips(t.0, t.1),
        );
        assert!(
            out.edges
                .iter()
                .any(|e| e.seg == s || e.seg == s.reversed()),
            "{s:?}"
        );
    }
}

/// The Pen's anchor tools (legacy 5.5's own, over VNC, job m4-gui-anchor) on our Pen document:
/// Add Anchor Point splits a cubic where clicked, Delete Anchor Point joins two keeping their outer
/// handles, Convert Anchor Point retracts handles (click) or pulls them out (drag). The rewritten
/// cubics' records equal legacy 5.5's.
#[test]
fn anchor_tools_like_legacy() {
    use ide_geom::cubic::{add_anchor, convert_anchor, delete_anchor, match_records};
    use ide_geom::pen::{Anchor, cubic_records, shape};
    let tw = |x: f64, y: f64| (x * 20.0, y * 20.0);
    let smooth = |p: (f64, f64), h: (f64, f64)| Anchor {
        p: tw(p.0, p.1),
        cout: Some(tw(h.0, h.1)),
        cin: Some(tw(2.0 * p.0 - h.0, 2.0 * p.1 - h.1)),
    };
    let corner = |p: (f64, f64)| Anchor::corner(tw(p.0, p.1));
    let closed = [
        corner((60.0, 200.0)),
        smooth((160.0, 180.0), (200.0, 190.0)),
        smooth((220.0, 280.0), (180.0, 320.0)),
        corner((60.0, 300.0)),
    ];
    let object = [
        smooth((320.0, 200.0), (360.0, 150.0)),
        smooth((440.0, 250.0), (420.0, 320.0)),
        corner((320.0, 320.0)),
    ];
    let k = ide_geom::seg::PER_TWIP as f64 * 20.0;
    let px = |x: i64, y: i64| Pt::twips(x * 20, y * 20);
    let records = |recs: &[ide_xfl::cubics::Record]| -> Vec<String> {
        let mut v: Vec<String> = recs
            .iter()
            .map(|r| ide_xfl::cubics::write(std::slice::from_ref(r)))
            .collect();
        v.sort();
        v
    };
    let setup = |a: &[Anchor]| {
        let m = shape(a, true, 10.0, 1, 1);
        let segs = match_records(&m, &cubic_records(a, true, 10.0));
        (m, segs)
    };
    // Add: a click at (220, 219) on the cubic from (160, 180) to (220, 280).
    let (m, segs) = setup(&closed);
    // Legacy 5.5 split a hair further along (where exactly the click fell, and its own arithmetic):
    // its cubic's points are within a twip of ours, the quadratics' within 3.
    let (out, recs) = add_anchor(&m, &segs, (220.0 * k, 219.0 * k), 5.0 * k).unwrap();
    assert!(out.check().is_empty());
    let legacy = ide_xfl::cubics::parse(
        "!3200 3600(;3602,3700 4104,4002 4403,4379q3200 3600Q3512 3678q3840 3886Q4185 4104q4403 4379);\
         !4403 4379(;4700,4754 4798,5202 4400,5600q4403 4379Q4645 4685q4662 4981Q4681 5319q4400 5600);",
    )
    .unwrap();
    let mut ours = recs.clone();
    ours.sort_by_key(|r| r.start);
    assert_eq!(ours.len(), 2);
    let pts = |r: &ide_xfl::cubics::Record| -> Vec<(i32, i32)> {
        std::iter::once(r.start)
            .chain(r.cubic.iter().copied())
            .chain(r.pieces.iter().flat_map(|p| p.points.iter().copied()))
            .map(|(x, y)| (x.0, y.0))
            .collect()
    };
    for (a, b) in ours.iter().zip(&legacy) {
        let (pa, pb) = (pts(a), pts(b));
        assert_eq!(pa.len(), pb.len(), "{a:?}");
        for (x, y) in pa.iter().zip(&pb) {
            assert!(
                (x.0 - y.0).abs() <= 768 && (x.1 - y.1).abs() <= 768,
                "{a:?} vs {b:?}"
            );
        }
    }
    // Convert, click: the smooth anchor at (220, 280) becomes a corner.
    let (out, recs) = convert_anchor(&m, &segs, px(220, 280), None).unwrap();
    assert!(out.check().is_empty());
    assert_eq!(
        records(&recs),
        [
            "!3200 3600(;4000,3800 4400,5600 4400,5600q3200 3600Q3700 3725q4100 4675Q4300 5150q4400 5600);",
            "!4400 5600(;4400,5600 1200,6000 1200,6000q4400 5600 1200 6000);",
        ]
    );
    // Convert, drag: from the corner at (60, 200) to (100, 170). The cubics are legacy 5.5's
    // exactly; legacy 5.5 approximated the first's second half by two quadratics (split again at t
    // = ¾, by a rule not found: halves with larger errors stay whole) where we use one.
    let (out, recs) = convert_anchor(&m, &segs, px(60, 200), Some(px(100, 170))).unwrap();
    assert!(out.check().is_empty());
    let got = records(&recs);
    assert!(
        got[0]
            .starts_with("!1200 4000(;2000,3400 2400,3400 3200,3600q1200 4000Q1771 3571q2200 3500")
    );
    assert_eq!(
        got[1],
        "!1200 6000(;1200,6000 400,4600 1200,4000q1200 6000Q1000 5650q900 5225Q700 4375q1200 4000);"
    );
    // Delete: the drawing object's smooth anchor at (440, 250).
    let (m, segs) = setup(&object);
    let (out, recs) = delete_anchor(&m, &segs, px(440, 250)).unwrap();
    assert!(out.check().is_empty());
    assert_eq!(
        records(&recs),
        [
            "!6400 4000(;7200,3000 6400,6400 6400,6400q6400 4000Q6900 3375q6700 4825Q6600 5550q6400 6400);"
        ]
    );
    assert!(!ide_geom::select::vertices(&out).contains(&px(440, 250)));
}

/// An Alt-drag of an anchor with the Subselection tool on plain lines and curves, and a drag of a
/// line (legacy 5.5 over VNC): its records exactly.
#[test]
fn subselection_alt_drag_and_outline_drag_like_legacy() {
    use ide_geom::Seg;
    use ide_geom::cubic::{convert_anchor, match_records, move_outline};
    use ide_geom::map::{Edge, Map};
    let tw = |x: i64, y: i64| Pt::twips(x, y);
    let edge = |seg: Seg| Edge {
        seg,
        fill0: 0,
        fill1: 1,
        stroke: 1,
    };
    let written = |recs: &[ide_xfl::cubics::Record]| -> Vec<String> {
        recs.iter()
            .map(|r| ide_xfl::cubics::write(std::slice::from_ref(r)))
            .collect()
    };
    // The rectangle's corner (100, 130) to (120, 120), its edges in legacy 5.5's order.
    let m = Map {
        edges: [
            ((400, 2600), (2000, 2600)),
            ((2000, 4000), (400, 4000)),
            ((2000, 2600), (2000, 4000)),
            ((400, 4000), (400, 2600)),
        ]
        .map(|(a, b)| edge(Seg::line(tw(a.0, a.1), tw(b.0, b.1))))
        .to_vec(),
    };
    let (out, recs) = convert_anchor(&m, &[], tw(2000, 2600), Some(tw(2400, 2400))).unwrap();
    assert!(out.check().is_empty());
    assert_eq!(
        written(&recs),
        [
            "!400 2600(;400,2600 2400,2400 2000,2600q400 2600Q900 2550q1350 2525Q2250 2475q2000 2600);",
            "!2000 2600(;1600,2800 2000,4000 2000,4000q2000 2600Q1750 2725q1850 3375Q1900 3700q2000 4000);",
        ]
    );
    // A click on a plain corner changes nothing.
    assert!(convert_anchor(&m, &[], tw(2000, 2600), None).is_none());
    // Its lower line dragged by (10, 20): all of it moves, with the cubics' records.
    let segs = match_records(&out, &recs);
    assert_eq!(segs.len(), 2);
    let line = (out.edges.iter())
        .position(|e| e.seg.from == tw(2000, 4000) && e.seg.to == tw(400, 4000))
        .unwrap();
    let d = (200.0 * 256.0, 400.0 * 256.0);
    let (moved, recs) = move_outline(&out, &segs, line, d);
    assert!(moved.check().is_empty());
    assert_eq!(moved.edges.len(), out.edges.len());
    assert!(
        (moved.edges.iter()).all(|e| out
            .edges
            .iter()
            .any(|o| o.seg.shifted(d) == e.seg || o.seg.shifted(d).reversed() == e.seg)),
        "{moved:?}"
    );
    assert_eq!(match_records(&moved, &recs).len(), 2);

    // An oval's bottom (180, 210), between plain curves, to (190, 230).
    let curve = |a: (i64, i64), c: (i64, i64), b: (i64, i64)| Seg {
        ctrl: Some(tw(c.0, c.1)),
        ..Seg::line(tw(a.0, a.1), tw(b.0, b.1))
    };
    let m = Map {
        edges: vec![
            edge(curve((3600, 4200), (4014, 4200), (4307, 3966))),
            edge(curve((2893, 3966), (3186, 4200), (3600, 4200))),
        ],
    };
    let (_, recs) = convert_anchor(&m, &[], tw(3600, 4200), Some(tw(3800, 4600))).unwrap();
    let got = written(&recs);
    assert!(
        got[0].starts_with("!3600 4200(;3800,4600 4112,4122 4307,3966q"),
        "{got:?}"
    );
    assert!(
        got[1].starts_with("!2893 3966(;3088,4122 3400,3800 3600,4200q"),
        "{got:?}"
    );
}
