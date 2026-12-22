//! Tests of `stage.rs`.

/// Shift-drag directions as legacy 5.5 keeps them.
#[test]
fn shift_keeps_moves_to_45_degrees() {
    assert_eq!(super::constrain_45((40.0, 10.0)), (40.0, 0.0));
    assert_eq!(super::constrain_45((10.0, 40.0)), (0.0, 40.0));
    assert_eq!(super::constrain_45((40.0, 35.0)), (40.0, 40.0));
    assert_eq!(super::constrain_45((40.0, 25.0)), (40.0, 40.0));
    assert_eq!(super::constrain_45((-40.0, 25.0)), (-40.0, 40.0));
}
use super::*;

/// The 3D gizmos' handles and cursors where legacy 5.5 showed them: pointer offsets from the 3D
/// centre, of a clip not turned.
#[test]
fn gizmo_handles_as_legacy() {
    use crate::cursors::Cursor::{self, Axis};
    let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let c = egui::pos2(634.0, 531.0);
    let at = |rotation, x, y| {
        gizmo_handle(rotation, c, &axes, egui::pos2(x, y)).map_or(Cursor::WhiteArrow, handle_cursor)
    };
    for (x, y, want) in [
        (350.0, 520.0, Cursor::WhiteArrow),
        (634.0, 500.0, Axis(Some('X'))),
        (660.0, 531.0, Axis(Some('Y'))),
        (669.0, 496.0, Axis(Some('Z'))),
        (694.0, 531.0, Axis(None)),
        (634.0, 531.0, Axis(None)),
        (615.0, 515.0, Cursor::WhiteArrow),
    ] {
        assert_eq!(at(true, x, y), want, "rotation {x} {y}");
    }
    for (x, y, want) in [
        (634.0, 487.0, Axis(Some('Y'))),
        (634.0, 510.0, Cursor::WhiteArrow),
        (680.0, 531.0, Axis(Some('X'))),
        (657.0, 531.0, Cursor::WhiteArrow),
        (634.0, 531.0, Axis(Some('Z'))),
        (610.0, 510.0, Cursor::WhiteArrow),
    ] {
        assert_eq!(at(false, x, y), want, "translation {x} {y}");
    }
}

/// The rulers mark what is moved, drawn or marqueed, keep the marks after release, and a click on
/// empty stage clears them.
#[test]
fn ruler_marks_as_legacy() {
    use crate::session::Tool;
    let doc = ide_model::Document::new_blank("t.fla");
    let mut s = Session::new("t.fla".into(), doc, None);
    s.fill = Some(ide_geom::xfl::Paint::solid("#FF0000"));
    s.add_primitive(false, (100.0, 150.0), (180.0, 190.0))
        .unwrap();
    s.selection.clear();
    let mut v = StageView::default();
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut frame = |v: &mut StageView, s: &mut Session, events: Vec<egui::Event>| {
        time += 1.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                pos2(0.0, 0.0),
                Vec2::new(1000.0, 800.0),
            )),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            v.show(ui, s);
        });
        out.textures_delta.clear();
    };
    frame(&mut v, &mut s, vec![]);
    let press = |p, pressed| egui::Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let mut drag = |v: &mut StageView, s: &mut Session, a: egui::Pos2, b: egui::Pos2| {
        frame(v, s, vec![egui::Event::PointerMoved(a)]);
        frame(v, s, vec![press(a, true)]);
        let pressed = v.ruler_marks;
        if a != b {
            frame(v, s, vec![egui::Event::PointerMoved(a + (b - a) / 2.0)]);
            frame(v, s, vec![egui::Event::PointerMoved(b)]);
        }
        frame(v, s, vec![press(b, false)]);
        frame(v, s, vec![]);
        (pressed, v.ruler_marks)
    };
    s.tool = Tool::Selection;
    let (a, b) = (pos2(60.0, 60.0), pos2(90.0, 75.0));
    let (pressed, kept) = drag(&mut v, &mut s, a, b);
    assert_eq!(pressed, None, "a press marks nothing");
    let m = kept.expect("a marquee marks the rulers");
    let zoom = f64::from(b.x - a.x) / (m[2] - m[0]);
    let to_screen =
        |x: f64, y: f64| a + Vec2::new(((x - m[0]) * zoom) as f32, ((y - m[1]) * zoom) as f32);
    // A shape drawn.
    s.tool = Tool::Line;
    let (_, kept) = drag(
        &mut v,
        &mut s,
        to_screen(300.0, 50.0),
        to_screen(340.0, 80.0),
    );
    let near = |got: Option<[f64; 4]>, want: [f64; 4]| {
        let got = got.expect("marks");
        assert!(
            got.iter().zip(want).all(|(g, w)| (g - w).abs() < 3.0),
            "{got:?} {want:?}"
        );
    };
    near(kept, [300.0, 50.0, 340.0, 80.0]);
    // The primitive moved: its box where it is let go.
    s.tool = Tool::Selection;
    let (_, kept) = drag(
        &mut v,
        &mut s,
        to_screen(140.0, 170.0),
        to_screen(160.0, 200.0),
    );
    near(kept, [120.0, 180.0, 200.0, 220.0]);
    // A click on empty stage.
    let e = to_screen(400.0, 300.0);
    assert_eq!(drag(&mut v, &mut s, e, e).1, None);
}

/// The bottom edge dragged 50 px right skews the path about its top (x += 0.5·y over a height of
/// 100); Shift turns in steps of 45°.
#[test]
fn path_skew_and_rotate_drags() {
    let skew = PathDrag::Skew {
        edge: (0, 1),
        b: (0.0, -20.0, 173.15, 80.0),
        from: (40.0, 80.0),
        now: (90.0, 80.0),
    };
    assert_eq!(skew.linear(), Some(([1.0, 0.0, 0.5, 1.0], (0.0, -20.0))));
    let turn = |shift| PathDrag::Rotate {
        centre: (0.0, 0.0),
        from: (10.0, 0.0),
        now: (10.0, 9.0),
        shift,
    };
    let (l, _) = turn(true).linear().unwrap();
    let r = std::f64::consts::FRAC_PI_4;
    assert!((l[0] - r.cos()).abs() < 1e-12 && (l[1] - r.sin()).abs() < 1e-12);
    let (l, _) = turn(false).linear().unwrap();
    assert!((l[1] - 9f64.atan2(10.0).sin()).abs() < 1e-12);
}

/// Option-click with the Rectangle Primitive tool, then OK in Rectangle Settings (100 × 100, from
/// center) at (216, 180): a rectangle primitive at (166, 130), 100 × 100; with the Oval Primitive
/// tool an oval primitive.
#[test]
fn option_click_primitives_as_legacy() {
    let doc = ide_model::Document::new_blank("t.fla");
    let mut s = Session::new("t.fla".into(), doc, None);
    s.fill = Some(ide_geom::xfl::Paint::solid("#FF0000"));
    let mut v = StageView::default();
    for (oval, at) in [(false, (216.0, 180.0)), (true, (416.0, 280.0))] {
        let d = ShapeDialog {
            oval,
            primitive: true,
            at,
            width: 100.0,
            height: 100.0,
            radius: 0.0,
            center: true,
        };
        v.shape_dialog_ok(&mut s, &d);
        assert_eq!(s.selection.len(), 1);
        let er = s.selection[0];
        let el = s
            .timeline()
            .and_then(|t| t.layers.as_ref()?.iter().nth(er.layer))
            .and_then(|l| l.frames.as_ref()?.iter().nth(er.keyframe))
            .and_then(|f| f.elements.as_ref()?.iter().nth(er.element))
            .cloned();
        match el {
            Some(ide_model::PageElement::Primitive(p)) => assert_eq!(
                p.kind,
                if oval {
                    "DOMOvalObject"
                } else {
                    "DOMRectangleObject"
                }
            ),
            other => panic!("not a primitive: {other:?}"),
        }
        let b = s.element_bounds(er).unwrap();
        assert!(
            (b.0 - (at.0 - 50.0)).abs() < 1.0 && (b.1 - (at.1 - 50.0)).abs() < 1.0,
            "{b:?}"
        );
    }
}

/// Dragging a scaled rectangle primitive's corner handle: the drag is read in the
/// primitive's own coordinates, so a 40-pixel drag on a 2× primitive is a radius of 20.
#[test]
fn primitive_handle_drag() {
    let doc = ide_model::Document::new_blank("t.fla");
    let mut s = Session::new("t.fla".into(), doc, None);
    s.fill = Some(ide_geom::xfl::Paint::solid("#FF0000"));
    s.add_primitive(false, (40.0, 120.0), (200.0, 220.0))
        .unwrap();
    let er = s.selection[0];
    let (_, hs) = primitive_handles(&s).unwrap();
    assert_eq!(
        hs[0],
        (ide_command::primitive::Handle::Corner(0), (40.0, 120.0))
    );
    let opts = primitive_drag_options(&s, er, hs[0].0, (60.0, 120.0)).unwrap();
    s.set_primitive_options(er, &opts).unwrap();
    let (_, hs) = primitive_handles(&s).unwrap();
    assert_eq!(hs[0].1, (60.0, 120.0), "the handle sits in by the radius");
    // Scale it 2× about (40, 120).
    s.edit(
        "Scale",
        ide_command::Command::SetMatrix {
            path: s.path(er),
            matrix: [2.0, 0.0, 0.0, 2.0, -40.0, -120.0],
        },
    )
    .unwrap();
    let opts = primitive_drag_options(&s, er, hs[1].0, (360.0 - 40.0, 120.0)).unwrap();
    assert_eq!(opts.radii, [20.0; 4]);
}

/// Subselection: stage and shape coordinates, and what a drag does.
#[test]
fn subselection_drags() {
    let m = [2.0, 0.0, 0.0, 2.0, 10.0, 20.0];
    let l = to_local(m, (30.0, 60.0));
    assert_eq!(l, (10.0 * EU, 20.0 * EU));
    assert_eq!(to_stage(m, l), (30.0, 60.0));
    let rect = ide_geom::ops::rect(0, 0, 2000, 2000, 1, 1);
    let corner = ide_geom::Pt::twips(2000, 0);
    let (moved, _) = subsel_result(
        &rect,
        &[],
        SubselGrab::Anchor(corner),
        (2600.0 * 256.0, -400.0 * 256.0),
    );
    assert!(ide_geom::select::vertices(&moved).contains(&ide_geom::Pt::twips(2600, -400)));
    assert!(!ide_geom::select::vertices(&moved).contains(&corner));
    let oval = ide_geom::ops::oval(0, 0, 2000, 1200, 1, 1);
    let i = (0..oval.edges.len())
        .find(|&i| oval.edges[i].seg.ctrl.is_some())
        .unwrap();
    let c = oval.edges[i].seg.ctrl.unwrap();
    let (bent, _) = subsel_result(
        &oval,
        &[],
        SubselGrab::Control(i),
        (c.f().0 + 5120.0, c.f().1),
    );
    assert!(bent.check().is_empty());
    assert!(
        bent.edges
            .iter()
            .any(|e| e.seg.ctrl == Some(ide_geom::Pt::new(c.x + 5120, c.y)))
    );
    // A pen path: its anchors and cubic handles, as legacy 5.5 edits them.
    let smooth = |p: (f64, f64), h: (f64, f64)| ide_geom::pen::Anchor {
        p,
        cout: Some(h),
        cin: Some((2.0 * p.0 - h.0, 2.0 * p.1 - h.1)),
    };
    let a = [
        smooth((1000.0, 2000.0), (1800.0, 800.0)),
        smooth((3000.0, 2000.0), (3800.0, 3200.0)),
    ];
    let pen = ide_geom::pen::shape(&a, false, 10.0, 0, 1);
    let segs = ide_geom::cubic::match_records(&pen, &ide_geom::pen::cubic_records(&a, false, 10.0));
    let end = ide_geom::Pt::twips(3000, 2000);
    let hs = subsel_handles(&pen, &segs, end);
    assert_eq!(hs.len(), 1);
    let (pulled, recs) = subsel_result(&pen, &segs, hs[0].0, (3000.0 * 256.0, 3600.0 * 256.0));
    assert!(pulled.check().is_empty());
    assert_eq!(recs.len(), 1);
}

/// The Gradient Transform handles: where they are per kind, and what dragging does.
#[test]
fn gradient_transform_handles() {
    use ide_geom::xfl::{FillFrame, FrameKind};
    let f = FillFrame {
        centre: (100.0, 100.0),
        ex: (50.0, 0.0),
        ey: (0.0, 30.0),
        kind: FrameKind::Linear,
        focal: 0.0,
    };
    let hs = frame_handles(&f);
    assert_eq!(hs.len(), 3);
    assert!(hs.contains(&(FrameHandle::Width, (150.0, 100.0))));
    assert!(hs.contains(&(FrameHandle::Rotate, (150.0, 70.0))));
    let b = FillFrame {
        kind: FrameKind::Bitmap(40.0, 30.0),
        ..f
    };
    let hb = frame_handles(&b);
    assert_eq!(hb.len(), 7);
    assert!(hb.contains(&(FrameHandle::Width, (50.0, 100.0))));
    assert!(hb.contains(&(FrameHandle::Size, (50.0, 130.0))));
    assert!(hb.contains(&(FrameHandle::SkewTop, (100.0, 70.0))));
    assert!(hb.contains(&(FrameHandle::SkewRight, (150.0, 100.0))));
    let wider = drag_frame(b, FrameHandle::Width, (50.0, 100.0), (30.0, 100.0));
    assert_eq!(wider.ex, (70.0, 0.0));
    let r = FillFrame {
        kind: FrameKind::Radial,
        ey: (0.0, 50.0),
        focal: 0.5,
        ..f
    };
    let hr = frame_handles(&r);
    assert!(hr.contains(&(FrameHandle::Focal, (125.0, 100.0))));
    let size = hr.iter().find(|h| h.0 == FrameHandle::Size).unwrap().1;
    assert!((size.0 - 148.296).abs() < 1e-3 && (size.1 - 112.941).abs() < 1e-3);
    let fr = drag_frame(r, FrameHandle::Focal, (125.0, 100.0), (90.0, 120.0));
    assert_eq!(fr.focal, -51.0 / 255.0);
    let moved = drag_frame(f, FrameHandle::Centre, (100.0, 100.0), (110.0, 90.0));
    assert_eq!(moved.centre, (110.0, 90.0));
    let wide = drag_frame(f, FrameHandle::Width, (150.0, 100.0), (200.0, 130.0));
    assert_eq!(wide.ex, (100.0, 0.0));
}

/// The Pen's input: clicks make corners, a drag makes a smooth point, pressing on the
/// first point closes, a double click on the last ends the path open.
#[test]
fn pen_input() {
    let mut p = PenPath::default();
    p.press((0.0, 0.0), 4.0, false);
    assert!(p.release().is_none());
    p.press((100.0, 0.0), 4.0, false);
    p.drag_alt((130.0, 20.0), false);
    assert!(p.release().is_none());
    let a = p.anchors[1];
    assert_eq!(a.cout, Some((130.0, 20.0)));
    assert_eq!(a.cin, Some((70.0, -20.0)));
    p.press((100.0, 100.0), 4.0, false);
    p.release();
    // Close on the first point.
    p.press((2.0, 1.0), 4.0, false);
    let (anchors, closed) = p.release().expect("closed");
    assert!(closed);
    assert_eq!(anchors.len(), 3);
    assert!(!p.active());

    // Open: a double click on the last point adds nothing and ends the path.
    p.press((0.0, 0.0), 4.0, false);
    p.release();
    p.press((50.0, 0.0), 4.0, false);
    p.release();
    p.press((50.0, 0.0), 4.0, false);
    p.release();
    let (anchors, closed) = p.finish().expect("open path");
    assert!(!closed);
    assert_eq!(anchors.len(), 2);
    // One point is no path.
    p.press((0.0, 0.0), 4.0, false);
    assert!(p.finish().is_none());
    // Shift keeps the segment at 45°.
    p.press((0.0, 0.0), 4.0, false);
    p.press((100.0, 90.0), 4.0, true);
    let q = p.anchors[1].p;
    assert!((q.0 - q.1).abs() < 1e-9, "{q:?}");
}

fn drag(handle: Option<usize>, start: (f64, f64), now: (f64, f64)) -> TransformDrag {
    TransformDrag {
        skew: None,
        er: None,
        frame: TransformBox {
            m: ide_render::IDENTITY,
            r: (0.0, 0.0, 100.0, 100.0),
        },
        handle,
        pivot: (50.0, 50.0),
        corner: None,
        start,
        now,
        shape: true,
        alt: false,
        shift: false,
    }
}

fn close(a: [f64; 6], b: [f64; 6]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
}

#[test]
fn corner_and_edge_scales_keep_the_opposite_handle() {
    // Bottom-right corner to (200, 150): scale 2 × 1.5 about the top left.
    let t = drag(Some(4), (100.0, 100.0), (200.0, 150.0));
    assert!(close(t.by(), [2.0, 0.0, 0.0, 1.5, 0.0, 0.0]));
    // Left edge to x = 50: scale 0.5 in x about the right edge (x = 100).
    let t = drag(Some(7), (0.0, 50.0), (50.0, 70.0));
    assert!(close(t.by(), [0.5, 0.0, 0.0, 1.0, 50.0, 0.0]));
}

#[test]
fn word_stops() {
    let t: Vec<char> = "Hello, big world".chars().collect();
    assert_eq!(word_stop(&t, 16, true), 11);
    assert_eq!(word_stop(&t, 11, true), 7);
    assert_eq!(word_stop(&t, 7, true), 0);
    assert_eq!(word_stop(&t, 0, false), 5);
    assert_eq!(word_stop(&t, 5, false), 10);
    assert_eq!(word_stop(&t, 13, false), 16);
}

/// Option-drag beside a corner turns about the opposite corner (without Option, about the
/// transformation point).
#[test]
fn option_rotation_turns_about_the_opposite_corner() {
    let mut t = drag(None, (110.0, -10.0), (130.0, 40.0));
    t.corner = Some(2);
    t.alt = true;
    let m = t.by();
    let bl = crate::session::apply(m, (0.0, 100.0));
    assert!((bl.0).abs() < 1e-9 && (bl.1 - 100.0).abs() < 1e-9, "{bl:?}");
    assert!(m[1].abs() > 0.1, "turned");
    t.alt = false;
    let c = crate::session::apply(t.by(), (50.0, 50.0));
    assert!(
        (c.0 - 50.0).abs() < 1e-9 && (c.1 - 50.0).abs() < 1e-9,
        "{c:?}"
    );
}

/// Command-drag of a corner moves it alone, of a side both its corners; Shift tapers along the side
/// the drag runs along.
#[test]
fn distort_and_taper() {
    let c = [(300.0, 40.0), (400.0, 40.0), (400.0, 100.0), (300.0, 100.0)];
    assert_eq!(
        distorted(c, 4, (30.0, 20.0), false),
        [(300.0, 40.0), (400.0, 40.0), (430.0, 120.0), (300.0, 100.0)]
    );
    assert_eq!(
        distorted(c, 3, (20.0, 10.0), false),
        [(300.0, 40.0), (420.0, 50.0), (420.0, 110.0), (300.0, 100.0)]
    );
    assert_eq!(
        distorted(c, 4, (20.0, 2.0), true),
        [(300.0, 40.0), (400.0, 40.0), (420.0, 100.0), (280.0, 100.0)]
    );
    assert_eq!(
        distorted(c, 4, (1.0, 19.0), true),
        [(300.0, 40.0), (400.0, 21.0), (400.0, 119.0), (300.0, 100.0)]
    );
}

/// As legacy 5.5: with Shift the amount turned snaps to the nearest 45°
/// (about 40° turned 45°, about 15° none); without, it follows the pointer.
#[test]
fn shift_rotation_snaps_the_turn() {
    let turned = |deg: f64, shift: bool| {
        let a = deg.to_radians();
        let mut t = drag(
            None,
            (150.0, 50.0),
            (50.0 + 100.0 * a.cos(), 50.0 + 100.0 * a.sin()),
        );
        t.shift = shift;
        let m = t.by();
        m[1].atan2(m[0]).to_degrees()
    };
    assert!((turned(40.0, true) - 45.0).abs() < 1e-9);
    assert!(turned(15.0, true).abs() < 1e-9);
    assert!((turned(-70.0, true) + 90.0).abs() < 1e-9);
    assert!((turned(40.0, false) - 40.0).abs() < 1e-9);
}

/// A press a little off the handle's centre: the handle moves as far as the pointer does, so the
/// scale is the same as from the centre.
#[test]
fn handle_moves_by_the_drag_not_to_the_pointer() {
    // Right edge (x = 100) pressed 3 px inside, dragged 50 right: width 150, not 153.
    let t = drag(Some(3), (97.0, 50.0), (147.0, 50.0));
    assert!(
        close(t.by(), [1.5, 0.0, 0.0, 1.0, 0.0, 0.0]),
        "{:?}",
        t.by()
    );
}

/// A box turned 90° (an element rotated): its right edge handle is on the stage below,
/// and dragging it further down stretches the element along its own x axis.
#[test]
fn rotated_box_scales_along_its_own_axes() {
    let mut t = drag(Some(3), (0.0, 0.0), (0.0, 0.0));
    // Local (x, y) → stage (−y, x): local (100, 50) is stage (−50, 100).
    t.frame.m = [0.0, 1.0, -1.0, 0.0, 0.0, 0.0];
    let h = t.frame.handles()[3];
    assert!(
        (h.0 + 50.0).abs() < 1e-9 && (h.1 - 100.0).abs() < 1e-9,
        "{h:?}"
    );
    assert!(t.frame.contains((-50.0, 50.0)) && !t.frame.contains((50.0, 50.0)));
    t.start = h;
    t.now = (-30.0, 200.0);
    // Twice as long down the stage (its x), unchanged across (its y); the left edge
    // (stage y = 0) stays put.
    let m = t.by();
    assert!(close(m, [1.0, 0.0, 0.0, 2.0, 0.0, 0.0]), "{m:?}");
}

/// As legacy 5.5: the bottom-right handle of a 100 × 60 box with its
/// transformation point in the centre dragged by (+20, +10) (and +10, +30).
#[test]
fn scale_handles_with_shift_and_alt() {
    let mut t = drag(Some(4), (100.0, 60.0), (120.0, 70.0));
    t.frame.r = (0.0, 0.0, 100.0, 60.0);
    t.pivot = (50.0, 30.0);
    // An instance: about the transformation point; Alt about the opposite corner.
    t.shape = false;
    let m = t.by();
    assert!(close(m, [1.4, 0.0, 0.0, 4.0 / 3.0, -20.0, -10.0]), "{m:?}");
    t.alt = true;
    let m = t.by();
    assert!(close(m, [1.2, 0.0, 0.0, 7.0 / 6.0, 0.0, 0.0]), "{m:?}");
    // Shift: proportional, the smaller factor.
    t.alt = false;
    t.shift = true;
    let m = t.by();
    assert!(
        close(m, [4.0 / 3.0, 0.0, 0.0, 4.0 / 3.0, -50.0 / 3.0, -10.0]),
        "{m:?}"
    );
    t.alt = true;
    t.now = (110.0, 90.0);
    let m = t.by();
    assert!(close(m, [1.1, 0.0, 0.0, 1.1, 0.0, 0.0]), "{m:?}");
    // A raw shape: the other way round. Alt about the centre; with Shift (+10, +30)
    // 1.2 (across) rather than 2.0 (down).
    t.shape = true;
    t.shift = false;
    t.now = (120.0, 70.0);
    let m = t.by();
    assert!(close(m, [1.4, 0.0, 0.0, 4.0 / 3.0, -20.0, -10.0]), "{m:?}");
    t.shift = true;
    t.now = (110.0, 90.0);
    let m = t.by();
    assert!(close(m, [1.2, 0.0, 0.0, 1.2, -10.0, -6.0]), "{m:?}");
    t.alt = false;
    t.shift = false;
    t.now = (120.0, 70.0);
    let m = t.by();
    assert!(close(m, [1.2, 0.0, 0.0, 7.0 / 6.0, 0.0, 0.0]), "{m:?}");
}

/// As legacy 5.5, on a 100 × 60 box: the top side dragged 40 right about
/// the centre (instance A: `c` −4/3, tx +40), about the bottom (B: `c` −2/3), and the
/// right side dragged 30 down about the centre (D: `b` 0.6, ty −30).
#[test]
fn edge_drags_skew_about_the_pivot_line() {
    let mut t = drag(None, (25.0, 0.0), (65.0, 0.0));
    t.frame.r = (0.0, 0.0, 100.0, 60.0);
    t.skew = Some((1, 30.0));
    let m = t.by();
    assert!(close(m, [1.0, 0.0, -4.0 / 3.0, 1.0, 40.0, 0.0]), "{m:?}");
    t.skew = Some((1, 60.0));
    let m = t.by();
    assert!(close(m, [1.0, 0.0, -2.0 / 3.0, 1.0, 40.0, 0.0]), "{m:?}");
    let mut t = drag(None, (100.0, 15.0), (100.0, 45.0));
    t.frame.r = (0.0, 0.0, 100.0, 60.0);
    t.skew = Some((3, 50.0));
    let m = t.by();
    assert!(close(m, [1.0, 0.6, 0.0, 1.0, 0.0, -30.0]), "{m:?}");
    // On the box's sides between the handles.
    let hs = handles((0.0, 0.0, 100.0, 60.0));
    assert_eq!(skew_side(&hs, (25.0, 2.0), 4.0), Some(1));
    assert_eq!(skew_side(&hs, (98.0, 40.0), 4.0), Some(3));
    assert_eq!(skew_side(&hs, (50.0, 30.0), 4.0), None);
    assert_eq!(skew_side(&hs, (1.0, 1.0), 4.0), None);
}

#[test]
fn rotation_turns_about_the_centre() {
    // From the right of the centre to below it: +90 degrees about (50, 50).
    let t = drag(None, (150.0, 50.0), (50.0, 150.0));
    let m = t.by();
    assert!(close(m, [0.0, 1.0, -1.0, 0.0, 100.0, 0.0]), "{m:?}");
    let p = t.map((50.0, 50.0));
    assert!((p.0 - 50.0).abs() < 1e-9 && (p.1 - 50.0).abs() < 1e-9);
}
