//! Tests of `session.rs`.

use super::*;

const DOM: &str = r##"<DOMDocument xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns="http://ns.adobe.com/xfl/2008/" xflVersion="2.1">
     <timelines>
          <DOMTimeline name="Scene 1">
               <layers>
                    <DOMLayer name="Layer 1" color="#4FFF4F">
                         <frames>
                              <DOMFrame index="0" keyMode="9728">
                                   <elements>
                                        <DOMShape isDrawingObject="true">
                                             <fills>
                                                  <FillStyle index="1">
                                                       <SolidColor color="#FF0000"/>
                                                  </FillStyle>
                                             </fills>
                                             <edges>
                                                  <Edge fillStyle1="1" edges="!0 0|2000 0!2000 0|2000 2000!2000 2000|0 2000!0 2000|0 0"/>
                                             </edges>
                                        </DOMShape>
                                   </elements>
                              </DOMFrame>
                         </frames>
                    </DOMLayer>
               </layers>
          </DOMTimeline>
     </timelines>
</DOMDocument>
"##;

fn session() -> Session {
    let mut x =
        ide_xfl::XflFiles::from_files([("DOMDocument.xml".to_owned(), DOM.as_bytes().to_vec())]);
    x.order = vec!["DOMDocument.xml".into()];
    let bytes = x.to_zip(ide_xfl::zip::DosTime::default());
    Session::new("t.fla".into(), load(bytes).unwrap(), None)
}

/// Edit ▸ Duplicate: the copy 10 screen pixels off (40 at 25%), on top, selected; one undo step.
/// Show All's rectangle covers both.
#[test]
fn duplicate_offsets_by_ten_screen_pixels() {
    let mut s = session();
    let tl = s.current().timeline.clone();
    s.selection = s.renderer.selectable(&tl, 0);
    assert_eq!(s.selection.len(), 1);
    s.duplicate().unwrap();
    s.zoom = 0.25;
    s.duplicate().unwrap();
    let [er] = s.selection[..] else {
        panic!("{:?}", s.selection)
    };
    assert_eq!(er.element, 2);
    let b = s.content_bounds().unwrap();
    assert!(b.0.abs() < 0.5 && b.1.abs() < 0.5, "{b:?}");
    assert!(
        (b.2 - 150.0).abs() < 0.5 && (b.3 - 150.0).abs() < 0.5,
        "{b:?}"
    );
    s.undo();
    s.undo();
    assert_eq!(s.renderer.selectable(&tl, 0).len(), 1);
}

#[test]
fn select_move_save_reopen_undo() {
    let mut s = session();
    let original = s.fla_bytes();
    let view = ide_render::View {
        width: 200,
        height: 200,
        zoom: 1.0,
        origin: (0.0, 0.0),
        aa_n: 4,
        background: ide_render::Rgba::new(255, 255, 255, 255),
        stage: None,
        matrix: ide_render::IDENTITY,
        grid: None,
        pixel_grid: None,
    };
    // The 100 × 100 px square is hit inside, not outside.
    let tl = s.current().timeline.clone();
    assert!(s.renderer.hit(&tl, 0, &view, (150.0, 150.0)).is_none());
    let er = s.renderer.hit(&tl, 0, &view, (50.0, 50.0)).expect("hit");
    s.selection = vec![er];
    s.move_selection(10.0, 5.0);
    assert!(s.dirty);
    let rect = s.renderer.element_rect(&tl, 0, er, &view).unwrap();
    assert!(
        (rect.0 - 10.0).abs() < 0.5 && (rect.1 - 5.0).abs() < 0.5,
        "{rect:?}"
    );
    // Survives saving and reopening.
    let saved = s.fla_bytes();
    let mut again = Session::new("t.fla".into(), load(saved).unwrap(), None);
    let r2 = again.renderer.element_rect(&tl, 0, er, &view).unwrap();
    assert!((r2.0 - rect.0).abs() < 1e-9 && (r2.1 - rect.1).abs() < 1e-9);
    // Undo gives back the original file.
    s.undo().unwrap();
    assert_eq!(s.fla_bytes(), original);
}

/// A document with one button instance at (10, 10): Up red, Over green, Down blue
/// (40 px squares), and, with `hit`, a Hit frame of 80 px.
fn button_session(hit: bool) -> Session {
    let square = |color: &str, size: u32| {
        let t = size * 20;
        format!(
            r#"<DOMShape><fills><FillStyle index="1"><SolidColor color="{color}"/></FillStyle></fills><edges><Edge fillStyle1="1" edges="!0 0|{t} 0!{t} 0|{t} {t}!{t} {t}|0 {t}!0 {t}|0 0"/></edges></DOMShape>"#
        )
    };
    let mut frames = String::new();
    let states = [
        ("#FF0000", 40),
        ("#00FF00", 40),
        ("#0000FF", 40),
        ("#000000", 80),
    ];
    for (i, (c, n)) in states.iter().enumerate().take(if hit { 4 } else { 3 }) {
        frames.push_str(&format!(
            r#"<DOMFrame index="{i}" keyMode="9728"><elements>{}</elements></DOMFrame>"#,
            square(c, *n)
        ));
    }
    let sym = format!(
        r#"<DOMSymbolItem xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns="http://ns.adobe.com/xfl/2008/" name="Btn" symbolType="button"><timeline><DOMTimeline name="Btn"><layers><DOMLayer name="Layer 1"><frames>{frames}</frames></DOMLayer></layers></DOMTimeline></timeline></DOMSymbolItem>"#
    );
    let dom = r#"<DOMDocument xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns="http://ns.adobe.com/xfl/2008/" xflVersion="2.1"><symbols><Include href="Btn.xml"/></symbols><timelines><DOMTimeline name="Scene 1"><layers><DOMLayer name="Layer 1"><frames><DOMFrame index="0" keyMode="9728"><elements><DOMSymbolInstance libraryItemName="Btn" symbolType="button"><matrix><Matrix tx="10" ty="10"/></matrix></DOMSymbolInstance></elements></DOMFrame></frames></DOMLayer></layers></DOMTimeline></timelines></DOMDocument>"#;
    let mut x = ide_xfl::XflFiles::from_files([
        ("DOMDocument.xml".to_owned(), dom.as_bytes().to_vec()),
        ("LIBRARY/Btn.xml".to_owned(), sym.into_bytes()),
    ]);
    x.order = vec!["DOMDocument.xml".into(), "LIBRARY/Btn.xml".into()];
    let bytes = x.to_zip(ide_xfl::zip::DosTime::default());
    Session::new("b.fla".into(), load(bytes).unwrap(), None)
}

/// Enable Simple Buttons: a button responds over its Hit frame's area (its Up frame's
/// without one) and shows its Over or Down frame.
#[test]
fn simple_buttons() {
    let view = ide_render::View {
        width: 120,
        height: 120,
        zoom: 1.0,
        origin: (0.0, 0.0),
        aa_n: 4,
        background: ide_render::Rgba::new(255, 255, 255, 255),
        stage: None,
        matrix: ide_render::IDENTITY,
        grid: None,
        pixel_grid: None,
    };
    let mut s = button_session(true);
    let tl = s.current().timeline.clone();
    let px = |img: &ide_render::Image| img.argb[30 * 120 + 30] & 0xFF_FFFF;
    assert_eq!(px(&s.renderer.render(&tl, 0, &view)), 0xFF_0000);
    // The Hit frame reaches past what the button shows.
    let er = s
        .renderer
        .button_at(&tl, 0, &view, (80.0, 80.0))
        .expect("in the hit area");
    assert_eq!(s.renderer.button_at(&tl, 0, &view, (30.0, 30.0)), Some(er));
    assert_eq!(s.renderer.button_at(&tl, 0, &view, (100.0, 100.0)), None);
    for (state, color) in [
        (ide_render::BUTTON_OVER, 0x00_FF00),
        (ide_render::BUTTON_DOWN, 0x00_00FF),
    ] {
        s.renderer.button_state = Some((tl.clone(), er, state));
        assert_eq!(px(&s.renderer.render(&tl, 0, &view)), color);
    }
    // The Hit frame itself never shows.
    s.renderer.button_state = None;
    assert_eq!(
        s.renderer.render(&tl, 0, &view).argb[80 * 120 + 80] & 0xFF_FFFF,
        0xFF_FFFF
    );
    // Without a Hit frame, the Up frame is the hit area.
    let mut s = button_session(false);
    assert_eq!(s.renderer.button_at(&tl, 0, &view, (80.0, 80.0)), None);
    assert!(s.renderer.button_at(&tl, 0, &view, (30.0, 30.0)).is_some());
}

/// A layer's outline view (the Timeline's outline column): its shapes drawn as one-pixel
/// outlines in the layer's colour, on the authoring stage only.
#[test]
fn layer_outline_view() {
    let mut s = session();
    let view = ide_render::View {
        width: 120,
        height: 120,
        zoom: 1.0,
        origin: (0.0, 0.0),
        aa_n: 4,
        background: ide_render::Rgba::new(255, 255, 255, 255),
        stage: None,
        matrix: ide_render::IDENTITY,
        grid: None,
        pixel_grid: None,
    };
    let tl = s.current().timeline.clone();
    let px = |s: &mut Session, x: usize, y: usize| {
        s.renderer.render(&tl, 0, &view).argb[y * 120 + x] & 0xFF_FFFF
    };
    assert_eq!(px(&mut s, 50, 50), 0xFF_0000);
    s.layer_action(LayerAction::Set(
        0,
        ide_command::layers::Prop::Outline(true),
    ))
    .unwrap();
    assert_eq!(px(&mut s, 50, 50), 0xFF_FFFF);
    // The square's left edge (x 0) in the layer's colour, #4FFF4F.
    let img = s.renderer.render(&tl, 0, &view);
    let edge = (0..3)
        .map(|x| img.argb[50 * 120 + x] & 0xFF_FFFF)
        .find(|&v| v != 0xFF_FFFF);
    let g = edge.expect("an outline");
    assert!(g >> 8 & 0xFF > 0xC0 && g >> 16 & 0xFF < 0xC0, "{g:06x}");
    // Published (not authoring), the layer draws as it is.
    s.renderer.authoring = false;
    assert_eq!(px(&mut s, 50, 50), 0xFF_0000);
}

/// Onion skin ranges and fades as legacy 5.5's: Marker Range 2 by default, clamped to the timeline,
/// faintest first; outlines twice as strong; anchored markers stay put; Edit Multiple Frames draws
/// the frames in full.
#[test]
fn onion_ranges() {
    let mut o = OnionSkin::default();
    assert!(o.frames(3, 7).is_empty());
    o.on = true;
    assert_eq!(o.range(3, 7), (1, 5));
    assert_eq!(o.range(0, 7), (0, 2));
    assert_eq!(o.range(6, 7), (4, 6));
    let f = o.frames(3, 7);
    let frames: Vec<u32> = f.iter().map(|x| x.0).collect();
    assert_eq!(frames, [1, 2, 3, 4, 5]);
    // Legacy 5.5's steps of 256.
    let of_256: Vec<f64> = f.iter().map(|x| x.1 * 256.0).collect();
    assert_eq!(of_256, [44.0, 57.0, 70.0, 83.0, 96.0]);
    assert!(f.windows(2).all(|w| w[0].1 < w[1].1));
    o.on = false;
    o.outlines = true;
    assert_eq!(o.frames(3, 7)[0].1 * 256.0, 88.0);
    o.before = ONION_ALL;
    o.after = ONION_ALL;
    assert_eq!(o.range(3, 7), (0, 6));
    o.anchored = Some(o.range(3, 7));
    o.set_marker(true, 2, 5);
    assert_eq!(o.range(5, 7), (2, 6));
    o.anchored = None;
    o.before = 2;
    o.after = 2;
    o.set_marker(false, 6, 3);
    assert_eq!((o.before, o.after), (2, 3));
    o.multiple = true;
    assert!(o.frames(3, 7).iter().all(|x| x.1 == 1.0));
}

/// Window ▸ Info's R/G/B/A over the probe's layout: the topmost element's own colour and alpha,
/// strokes included, through instances' colour effects, gradients as 0/0/0/0%, text anywhere in its
/// box, nothing as `None`.
#[test]
fn info_color_as_legacy() {
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.run_jsfl(
        "var doc = fl.getDocumentDOM(); var tl = doc.getTimeline();\n\
             function rect(name, l, t, r, b, color, stroke) {\n\
               if (name) tl.addNewLayer(name);\n\
               doc.selectNone();\n\
               doc.addNewRectangle({left: l, top: t, right: r, bottom: b}, 0, false, !stroke);\n\
               doc.selection = tl.layers[tl.currentLayer].frames[0].elements;\n\
               doc.setFillColor(color);\n\
               if (stroke) doc.setStroke('#00FF0080', 10, 'solid');\n\
               doc.selectNone();\n\
             }\n\
             function clip(n, mode) {\n\
               doc.selection = tl.layers[tl.currentLayer].frames[0].elements;\n\
               doc.convertToSymbol('movie clip', n, 'top left');\n\
               var e = doc.selection[0]; e.colorMode = mode; doc.selectNone(); return e;\n\
             }\n\
             rect(null, 20, 20, 120, 120, '#FF000080');\n\
             rect('blue', 200, 20, 300, 120, '#0000FF');\n\
             rect('over', 250, 20, 350, 120, '#FF000080');\n\
             rect('clip', 20, 200, 120, 300, '#00FF00');\n\
             var e = clip('g', 'alpha'); e = tl.layers[0].frames[0].elements[0];\n\
             e.colorMode = 'alpha'; e.colorAlphaPercent = 30;\n\
             rect('nested', 20, 320, 120, 380, '#FF000080');\n\
             e = clip('n', 'alpha'); e = tl.layers[0].frames[0].elements[0];\n\
             e.colorMode = 'alpha'; e.colorAlphaPercent = 50;\n\
             rect('adv', 200, 200, 300, 300, '#FF0000');\n\
             clip('t', 'advanced'); e = tl.layers[0].frames[0].elements[0];\n\
             e.colorMode = 'advanced'; e.colorRedPercent = 50; e.colorBlueAmount = 100;\n\
             e.colorAlphaPercent = 80;\n\
             rect('stroked', 400, 20, 500, 120, '#0000FF', true);\n\
             tl.addNewLayer('grad'); doc.selectNone();\n\
             var f = doc.getCustomFill('toolbar'); f.style = 'linearGradient';\n\
             f.colorArray = ['#0000FF', '#FFFF0080']; f.posArray = [0, 255];\n\
             doc.setCustomFill(f);\n\
             doc.addNewRectangle({left: 20, top: 400, right: 220, bottom: 450}, 0, false, true);\n\
             tl.addNewLayer('text');\n\
             doc.addNewText({left: 400, top: 200, right: 540, bottom: 260}, 'WWWW');\n\
             doc.selection = tl.layers[0].frames[0].elements;\n\
             doc.setElementTextAttr('size', 48);\n\
             doc.setElementTextAttr('fillColor', '#00FF0080');\n\
             doc.selectNone();",
    )
    .unwrap();
    let view = ide_render::View {
        width: 600,
        height: 500,
        zoom: 1.0,
        origin: (0.0, 0.0),
        aa_n: 1,
        background: ide_render::Rgba::new(0, 0, 0, 0),
        stage: None,
        matrix: ide_render::IDENTITY,
        grid: None,
        pixel_grid: None,
    };
    let mut at = |x: f64, y: f64| {
        s.info_color(&view, (x, y), (x, y)).map(|c| {
            (
                c.r,
                c.g,
                c.b,
                (f64::from(c.a) * 100.0 / 255.0).round() as u8,
            )
        })
    };
    assert_eq!(at(66.0, 70.0), Some((255, 0, 0, 50)), "half red");
    assert_eq!(at(216.0, 70.0), Some((0, 0, 255, 100)), "blue");
    assert_eq!(at(276.0, 70.0), Some((255, 0, 0, 50)), "red over blue");
    assert_eq!(at(66.0, 249.0), Some((0, 255, 0, 30)), "clip at 30%");
    assert_eq!(
        at(66.0, 350.0),
        Some((255, 0, 0, 25)),
        "50% in a clip at 50%"
    );
    assert_eq!(at(246.0, 249.0), Some((127, 0, 100, 80)), "advanced effect");
    assert_eq!(at(400.0, 70.0), Some((0, 255, 0, 50)), "stroke");
    assert_eq!(at(452.0, 70.0), Some((0, 0, 255, 100)), "inside the stroke");
    assert_eq!(at(30.0, 425.0), Some((0, 0, 0, 0)), "gradient");
    assert_eq!(at(560.0, 30.0), None, "empty stage");
    assert_eq!(at(-50.0, 30.0), None, "pasteboard");
    // Anywhere in the text box, between the glyphs too.
    let text = (0..60)
        .map(|i| at(402.0 + f64::from(i), 230.0))
        .collect::<Vec<_>>();
    assert!(text.iter().all(|c| *c == Some((0, 255, 0, 50))), "{text:?}");
}

/// Properties ▸ a symbol instance's settings: each one History step, saved as legacy 5.5 saves them
/// (scenarios pi_*), and undone in one step.
#[test]
fn instance_properties() {
    use ide_command::symbol::InstanceProp as P;
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.addNewRectangle({left: 100, top: 100, right: 200, bottom: 160}, 0);\n\
             d.selectAll();\n\
             d.convertToSymbol('movie clip', 'Box', 'center');",
    )
    .unwrap();
    let inst = |s: &Session| match ide_command::element(&s.doc, &s.path(s.selection[0])) {
        Some(ide_model::PageElement::SymbolInstance(i)) => i.clone(),
        _ => panic!("no instance"),
    };
    s.select_all();
    let steps = s.history.done().len();
    s.set_instance(P::Name("box1".into())).unwrap();
    assert_eq!(inst(&s).name.as_deref(), Some("box1"));
    s.set_instance(P::Behavior("graphic".into())).unwrap();
    let i = inst(&s);
    assert_eq!(i.symbol_type.as_deref(), Some("graphic"));
    assert_eq!(i.loop_mode.as_deref(), Some("loop"));
    s.set_instance(P::Loop("play once".into())).unwrap();
    s.set_instance(P::Behavior("button".into())).unwrap();
    let i = inst(&s);
    assert_eq!((i.loop_mode, i.name.as_deref()), (None, Some("box1")));
    s.set_instance(P::TrackAsMenu(true)).unwrap();
    s.set_instance(P::Render("export".into())).unwrap();
    s.set_instance(P::Visible(false)).unwrap();
    let i = inst(&s);
    assert_eq!(
        (
            i.track_as_menu,
            i.export_as_bitmap,
            i.cache_as_bitmap,
            i.is_visible
        ),
        (Some(true), Some(true), None, Some(false))
    );
    assert_eq!(s.history.done().len(), steps + 7);
    s.undo();
    assert_eq!(inst(&s).is_visible, None);
}

/// A mixed selection: a group and part of a merge shape (Shift adds one to the other)
/// move together in one step and are deleted together.
#[test]
fn mixed_element_and_part_selection() {
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.setCustomStroke({style: 'noStroke'});\n\
             d.addNewRectangle({left: 10, top: 20, right: 60, bottom: 60}, 0);\n\
             d.selectAll();\n\
             d.group();\n\
             d.selectNone();\n\
             d.addNewRectangle({left: 100, top: 20, right: 150, bottom: 60}, 0);\n\
             d.selectNone();",
    )
    .unwrap();
    let tl = s.current().timeline.clone();
    let find = |s: &Session, merge: bool| {
        s.renderer
            .selectable(&tl, 0)
            .into_iter()
            .find(|&er| ide_command::is_merge_shape(&s.doc, &s.path(er)) == merge)
    };
    let left = |s: &Session, merge: bool| {
        find(s, merge)
            .and_then(|er| ide_command::align::bounds(&s.doc, &s.path(er)))
            .map(|b| b[0] / 20.0)
    };
    let group = find(&s, false).unwrap();
    let shape = find(&s, true).unwrap();
    s.selection = vec![group];
    // Shift-picking the shape's fill keeps the group selected.
    assert!(s.pick_part(shape, (125.0, 40.0), 1.0, false, true));
    assert_eq!(s.selection, vec![group]);
    assert!(!s.parts.is_empty());
    let (g0, p0) = (left(&s, false).unwrap(), left(&s, true).unwrap());
    s.move_selection(5.0, 0.0);
    assert_eq!(left(&s, false), Some(g0 + 5.0));
    assert_eq!(left(&s, true), Some(p0 + 5.0));
    // Still selected where it landed: moving again moves both again.
    assert!(!s.parts.is_empty());
    s.move_selection(5.0, 0.0);
    assert_eq!(left(&s, false), Some(g0 + 10.0));
    assert_eq!(left(&s, true), Some(p0 + 10.0));
    // One step each.
    s.undo();
    s.undo();
    assert_eq!((left(&s, false), left(&s, true)), (Some(g0), Some(p0)));
    // Without Shift, picking the part drops the group.
    assert!(s.pick_part(shape, (125.0, 40.0), 1.0, false, false));
    assert!(s.selection.is_empty());
    // Both selected again: Delete takes both.
    s.selection = vec![find(&s, false).unwrap()];
    s.delete_selection().unwrap();
    assert!(s.renderer.selectable(&tl, 0).is_empty());
}

/// Raw shapes and guide layers as legacy 5.5 (whose numbers these are): a 60 × 60 rectangle at 40,
/// 40 and a 100 × 40 one at 240, 80.
fn two_raw() -> (Session, ide_command::FramePath) {
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.stroke = None;
    s.fill = Some(ide_geom::xfl::Paint::solid("#FF0000"));
    for (x, y, r, b) in [(40, 40, 100, 100), (240, 80, 340, 120)] {
        let m = ide_geom::ops::rect(x * 20, y * 20, r * 20, b * 20, 1, 1);
        s.draw_shape("Rectangle", &m).unwrap();
    }
    let f = s.draw_frame().unwrap();
    select_raw(&mut s, &f);
    (s, f)
}

fn select_raw(s: &mut Session, f: &ide_command::FramePath) {
    let p = ide_command::restyle::whole_part(&s.doc, f).unwrap();
    s.parts = vec![(f.clone(), p)];
}

/// The pieces of the frame's shape, as left, top, right, bottom.
fn raw_boxes(s: &Session, f: &ide_command::FramePath) -> Vec<[f64; 4]> {
    let m = ide_command::merge_map(&s.doc, f).unwrap();
    ide_geom::select::pieces(&m)
        .iter()
        .map(|p| {
            let b = ide_geom::select::bounds(p).unwrap();
            [b.0, b.1, b.2, b.3].map(|v| (v * 100.0).round() / 100.0)
        })
        .collect()
}

#[test]
fn raw_shapes_align_as_legacy() {
    use ide_command::align::{Edge, Op};
    // Each piece on its own, to each other and to the stage.
    for (op, stage, want) in [
        (
            Op::Align(Edge::VCenter),
            false,
            [[40.0, 50.0, 100.0, 110.0], [240.0, 60.0, 340.0, 100.0]],
        ),
        (
            Op::Align(Edge::Top),
            true,
            [[40.0, 0.0, 100.0, 60.0], [240.0, 0.0, 340.0, 40.0]],
        ),
        (
            Op::Align(Edge::Bottom),
            true,
            [[40.0, 340.0, 100.0, 400.0], [240.0, 360.0, 340.0, 400.0]],
        ),
    ] {
        let (mut s, f) = two_raw();
        s.align_to_stage = stage;
        let n = s.history.done().len();
        s.align_selection(op).unwrap();
        assert_eq!(raw_boxes(&s, &f), want, "{op:?}");
        assert_eq!(s.history.done().len(), n + 1);
        s.undo();
        assert_eq!(raw_boxes(&s, &f)[0], [40.0, 40.0, 100.0, 100.0]);
    }
    // Put over each other they stay two things until deselected.
    let (mut s, f) = two_raw();
    s.align_selection(Op::Align(Edge::Left)).unwrap();
    assert_eq!(raw_boxes(&s, &f), [[40.0, 40.0, 140.0, 120.0]]);
    s.align_selection(Op::Align(Edge::Top)).unwrap();
    assert_eq!(raw_boxes(&s, &f), [[40.0, 40.0, 140.0, 100.0]]);
    s.move_selection(10.0, 0.0);
    s.align_to_stage = true;
    s.align_selection(Op::Align(Edge::Right)).unwrap();
    assert_eq!(raw_boxes(&s, &f), [[450.0, 40.0, 550.0, 100.0]]);
    // Deselected: one.
    select_raw(&mut s, &f);
    s.align_selection(Op::Align(Edge::Left)).unwrap();
    assert_eq!(raw_boxes(&s, &f), [[0.0, 40.0, 100.0, 100.0]]);
}

/// What floating parts pass over comes to no harm.
#[test]
fn raw_shape_moved_over_another_and_on() {
    let (mut s, f) = two_raw();
    let reach = ide_geom::select::reach(3.0, 1.0);
    let er = s.renderer.selectable(&s.current().timeline.clone(), 0)[0];
    assert!(s.pick_part(er, (70.0, 70.0), reach, false, false));
    s.restyle_selection(
        &ide_command::restyle::Change::Set(ide_geom::xfl::Paint::solid("#00FF00")),
        |_| ide_command::restyle::Change::Keep,
        "Fill",
    )
    .unwrap();
    s.move_selection(220.0, 20.0);
    s.move_selection(0.0, 200.0);
    assert_eq!(
        raw_boxes(&s, &f),
        [[240.0, 80.0, 340.0, 120.0], [260.0, 260.0, 320.0, 320.0]]
    );
    // Option-drag: a copy; the piece itself stays.
    s.copy_selection_by(-200.0, 0.0).unwrap();
    assert_eq!(
        raw_boxes(&s, &f),
        [
            [60.0, 260.0, 120.0, 320.0],
            [240.0, 80.0, 340.0, 120.0],
            [260.0, 260.0, 320.0, 320.0]
        ]
    );
    assert_eq!(s.parts_bounds(), Some((60.0, 260.0, 120.0, 320.0)));
    // Shift-clicked again: no longer selected.
    assert!(s.pick_part(er, (90.0, 290.0), reach, false, true));
    assert!(s.parts.is_empty());
}

#[test]
fn raw_shapes_transform_as_legacy() {
    use ide_command::transform::{Op, Prop};
    for (op, want) in [
        (
            Op::Scale(2.0, 1.0),
            [[-110.0, 40.0, 10.0, 100.0], [290.0, 80.0, 490.0, 120.0]],
        ),
        (
            Op::Rotate(90.0),
            [[150.0, 130.0, 190.0, 230.0], [170.0, -70.0, 230.0, -10.0]],
        ),
        (
            Op::Scale(-1.0, 1.0),
            [[40.0, 80.0, 140.0, 120.0], [280.0, 40.0, 340.0, 100.0]],
        ),
    ] {
        let (mut s, f) = two_raw();
        s.transform_selection(op).unwrap();
        assert_eq!(raw_boxes(&s, &f), want, "{op:?}");
    }
    // The Transform panel on one: 200% wide, then turned by 30°, about its middle; the
    // fields keep what they say, and Remove Transform takes it all back.
    let (mut s, f) = two_raw();
    let er = s.renderer.selectable(&s.current().timeline.clone(), 0)[0];
    assert!(s.pick_part(er, (290.0, 100.0), 1.0, false, false));
    s.set_transform_props(&[(Prop::ScaleX, 2.0)]).unwrap();
    assert_eq!(s.parts_matrix()[0], 2.0);
    s.set_transform_props(&[(Prop::Rotation, 30.0)]).unwrap();
    let b = s.parts_bounds().unwrap();
    let near = |a: f64, b: f64| (a - b).abs() < 0.06;
    assert!(
        near(b.0, 193.4) && near(b.1, 32.7) && near(b.2 - b.0, 193.2) && near(b.3 - b.1, 134.6),
        "{b:?}"
    );
    s.transform_selection(Op::RemoveTransform).unwrap();
    let b = s.parts_bounds().unwrap();
    assert!(
        near(b.0, 240.0) && near(b.1, 80.0) && near(b.2, 340.0) && near(b.3, 120.0),
        "{b:?}"
    );
    assert_eq!(raw_boxes(&s, &f)[0], [40.0, 40.0, 100.0, 100.0]);
}

#[test]
fn colours_reach_raw_shapes_and_text_as_legacy() {
    use ide_command::restyle::Change;
    use ide_geom::xfl::{Paint, Pen};
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.fill = Some(Paint::solid("#FF0000"));
    let pen = s.stroke.clone().unwrap();
    s.draw_shape(
        "Rectangle",
        &ide_geom::ops::rect(800, 800, 2000, 2000, 1, 1),
    )
    .unwrap();
    s.text_new((40.0, 150.0), None).unwrap();
    s.text_type("abc");
    s.text_end();
    let f = s.draw_frame().unwrap();
    select_raw(&mut s, &f);
    let tl = s.current().timeline.clone();
    s.selection = s
        .renderer
        .selectable(&tl, 0)
        .into_iter()
        .filter(|er| !ide_command::is_merge_shape(&s.doc, &s.path(*er)))
        .collect();
    assert_eq!(s.selection.len(), 1);
    let text = |s: &Session| match ide_command::element(&s.doc, &s.path(s.selection[0])) {
        Some(PageElement::Text(t)) => ide_command::text::chars(t)[0].1.fill_color.clone(),
        e => panic!("{e:?}"),
    };
    let n = s.history.done().len();
    s.restyle_selection(
        &Change::Set(Paint::solid("#00FF00")),
        |_| Change::Keep,
        "Fill",
    )
    .unwrap();
    assert_eq!(text(&s).as_deref(), Some("#00FF00"));
    assert_eq!(s.part_paints().0, Some(Paint::solid("#00FF00")));
    assert_eq!(s.part_paints().1, Some(pen.clone()));
    let blue = Pen {
        paint: Paint::solid("#0000FF"),
        ..pen
    };
    s.restyle_selection(&Change::Keep, |_| Change::Set(blue.clone()), "Stroke")
        .unwrap();
    assert_eq!(s.part_paints().1, Some(blue));
    assert_eq!(text(&s).as_deref(), Some("#00FF00"), "text has no stroke");
    assert_eq!(s.history.done().len(), n + 2);
    // No fill: the outline stays, still selected.
    s.restyle_selection(&Change::Clear, |_| Change::Keep, "Fill")
        .unwrap();
    let m = ide_command::merge_map(&s.doc, &f).unwrap();
    assert!(m.edges.len() == 4 && m.edges.iter().all(|e| e.fill0 == 0 && e.fill1 == 0));
    // No stroke either: nothing is left, and the text is still the one selected.
    s.restyle_selection(&Change::Keep, |_| Change::Clear, "Stroke")
        .unwrap();
    assert!(s.parts.is_empty());
    assert_eq!(text(&s).as_deref(), Some("#00FF00"));
}

#[test]
fn guide_layers_select_as_any_other() {
    let (mut s, f) = two_raw();
    let tl = s.current().timeline.clone();
    s.layer_action(LayerAction::Set(
        f.layer,
        ide_command::layers::Prop::Type("guide".into()),
    ))
    .unwrap();
    assert_eq!(s.renderer.selectable(&tl, 0).len(), 1);
    s.select_all();
    assert!(!s.parts.is_empty());
}

/// New text in a group being edited is a member of it, and is what is being edited.
#[test]
fn text_in_a_group() {
    let (mut s, f) = two_raw();
    s.group_selection().unwrap();
    let er = s.selection[0];
    assert!(s.enter_group(er));
    s.text_new((40.0, 150.0), None).unwrap();
    s.text_type("abc");
    assert_eq!(
        s.edited_text().map(|t| ide_command::text::chars(t).len()),
        Some(3)
    );
    s.text_end();
    let inside = ide_command::FramePath {
        group: vec![er.element],
        ..f.clone()
    };
    let members = ide_command::list_ref(&s.doc, &inside).unwrap().unwrap();
    assert_eq!(members.items.len(), 2);
    assert_eq!(
        ide_command::frame_elements(&s.doc, &f).unwrap().items.len(),
        1
    );
}

/// Emptying a text in a group deletes that text, not the member whose place in the group is
/// the group's on its frame.
#[test]
fn emptied_text_in_a_group() {
    let (mut s, f) = two_raw();
    s.group_selection().unwrap();
    let er = s.selection[0];
    assert!(s.enter_group(er));
    for x in [40.0, 140.0] {
        s.text_new((x, 150.0), None).unwrap();
        s.text_type("abc");
        s.text_end();
    }
    let inside = ide_command::FramePath {
        group: vec![er.element],
        ..f.clone()
    };
    let members = |s: &Session| {
        let l = ide_command::list_ref(&s.doc, &inside).unwrap().unwrap();
        let texts = l
            .items
            .iter()
            .filter(|i| matches!(i, ide_model::Item::Typed(PageElement::Text(_))));
        (l.items.len(), texts.count())
    };
    assert_eq!(members(&s), (3, 2));
    let last = ide_command::ElementPath {
        timeline: f.timeline.clone(),
        layer: f.layer,
        keyframe: f.keyframe,
        element: vec![er.element, 2],
    };
    s.text_begin(last.clone(), 3);
    s.text_type("d");
    s.text_end();
    assert_eq!(
        s.selection.iter().map(|e| e.element).collect::<Vec<_>>(),
        [2]
    );
    s.text_begin(last, 4);
    for _ in 0..4 {
        s.text_delete(true);
    }
    s.text_end();
    assert_eq!(members(&s), (2, 1));
    s.undo();
    assert_eq!(members(&s), (3, 2));
}

/// A raw shape selected on a frame, scene or symbol that isn't shown any more isn't what Delete
/// deletes.
#[test]
fn raw_selection_goes_with_its_frame() {
    let start = || {
        let (mut s, f) = two_raw();
        s.select_frames((0, 0), (0, 1));
        s.frame_sel = None;
        s.selected_layer = Some(0);
        s.set_frame(0);
        s.frame_action(FrameAction::InsertFrame).unwrap();
        s.scene_action(SceneAction::Add).unwrap();
        s.go_to_scene(0);
        s.new_symbol("S", Default::default()).unwrap();
        s.exit_to(0);
        select_raw(&mut s, &f);
        assert!(!s.parts.is_empty());
        (s, f)
    };
    let gone = |mut s: Session, f: &ide_command::FramePath| {
        assert!(s.parts.is_empty());
        let before = raw_boxes(&s, f);
        s.delete_selection().unwrap();
        assert_eq!(raw_boxes(&s, f), before);
    };
    let (mut s, f) = start();
    s.set_frame(1);
    assert_eq!(s.current().frame, 1);
    gone(s, &f);
    let (mut s, f) = start();
    s.go_to_scene(1);
    gone(s, &f);
    let (mut s, f) = start();
    s.edit_symbol("S");
    gone(s, &f);
}

/// The Movie Explorer's and Find's rows are the frame's elements, also while a group is open.
#[test]
fn explorer_leaves_the_group() {
    use crate::movie_explorer::{ExplorerAct, Target};
    let (mut s, f) = two_raw();
    s.group_selection().unwrap();
    let er = s.selection[0];
    assert!(s.enter_group(er));
    s.explore(ExplorerAct::Go(Target::Element {
        timeline: f.timeline.clone(),
        layer: 0,
        keyframe: 0,
        element: 0,
        frame: 0,
    }));
    assert!(s.current().group.is_none());
    assert_eq!(s.selected_one(), Some(er));
}

/// Free Transform ▸ Distort and Envelope on part of a shape: a raw rectangle 300.400 × 40.100 with
/// a 4 px stroke, its fill alone selected.
#[test]
fn distort_and_envelope_parts() {
    let setup = || {
        let mut s = Session::new("t".into(), Document::new_blank("t"), None);
        s.run_jsfl(
            "var d = fl.getDocumentDOM();\n\
                 d.setFillColor('#FF0000'); d.setStroke('#000000', 4, 'solid');\n\
                 d.addNewRectangle({left: 300, top: 40, right: 400, bottom: 100}, 0);\n\
                 d.selectNone();",
        )
        .unwrap();
        let tl = s.current().timeline.clone();
        let er = s.renderer.selectable(&tl, 0)[0];
        assert!(s.pick_part(er, (350.0, 70.0), 1.0, false, false));
        let frame = s.frame_of(er);
        (s, frame)
    };
    // An edge of the frame's shape: from, to (pixels) and whether it is stroked.
    type E = ((f64, f64), (f64, f64), bool);
    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
    // The edges of the frame's shape: (from, to) in pixels, stroked or not.
    let edges = |s: &Session, frame: &ide_command::FramePath| -> Vec<E> {
        let m = ide_command::merge_map(&s.doc, frame).unwrap();
        m.edges
            .iter()
            .map(|e| {
                let (a, b) = (e.seg.from.f(), e.seg.to.f());
                ((a.0 / k, a.1 / k), (b.0 / k, b.1 / k), e.stroke != 0)
            })
            .collect()
    };
    let has = |v: &[E], a: (f64, f64), b: (f64, f64), st: bool| {
        v.iter()
            .any(|&(p, q, s)| s == st && ((p == a && q == b) || (p == b && q == a)))
    };

    // Distort: the bottom-right corner to (430, 120). As legacy 5.5: the quadrilateral's new sides
    // have no stroke, the strokes it covers are gone, top and left stay.
    let (mut s, frame) = setup();
    s.distort_parts([(300.0, 40.0), (400.0, 40.0), (430.0, 120.0), (300.0, 100.0)])
        .unwrap();
    let v = edges(&s, &frame);
    assert!(has(&v, (400.0, 40.0), (430.0, 120.0), false), "{v:?}");
    assert!(has(&v, (430.0, 120.0), (300.0, 100.0), false), "{v:?}");
    assert!(has(&v, (300.0, 40.0), (400.0, 40.0), true), "{v:?}");
    assert!(
        !v.iter().any(|&(p, q, _)| p.0 == 400.0 && q.0 == 400.0),
        "{v:?}"
    );
    assert!(!s.parts.is_empty(), "still selected");
    s.undo();
    assert_eq!(edges(&s, &frame).len(), 4);

    // Envelope: the bottom-middle anchor down 15: the bottom bows down, one step.
    let (mut s, frame) = setup();
    let m = ide_command::merge_map(&s.doc, &frame).unwrap();
    let part = s.parts[0].1.clone();
    let b = (300.0, 40.0, 400.0, 100.0);
    let env0 = ide_geom::ops::envelope_of(b);
    let hs = ide_geom::ops::envelope_handles(&env0);
    let bottom = (0..8).find(|&h| hs[h] == (350.0, 100.0)).unwrap();
    let env = ide_geom::ops::envelope_move(&env0, bottom, (0.0, 15.0));
    s.envelope_part(&frame, &m, &part, b, &env).unwrap();
    let low = ide_command::merge_map(&s.doc, &frame)
        .and_then(|m| ide_geom::select::bounds(&m))
        .unwrap();
    assert!(low.3 > 110.0, "{low:?}");
    assert!(!s.parts.is_empty());
}

/// Snap Align: box B dragged near box A's left edge or the stage's lines up within 4 px; off in
/// View ▸ Snapping, nothing.
#[test]
fn snap_align_boxes() {
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.width = 500; d.height = 160;\n\
             d.setCustomStroke({style: 'noStroke'});\n\
             d.addNewRectangle({left: 0, top: 0, right: 100, bottom: 60}, 0);\n\
             d.selectAll(); d.convertToSymbol('graphic', 'Box', 'top left');\n\
             var a = d.selection[0]; a.x = 60; a.y = 40;\n\
             d.library.addItemToDocument({x: 0, y: 0}, 'Box');\n\
             var b = d.selection[0]; b.x = 300; b.y = 70;\n\
             d.selectNone();",
    )
    .unwrap();
    let tl = s.current().timeline.clone();
    let all = s.renderer.selectable(&tl, 0);
    let b = *all
        .iter()
        .find(|&&er| s.element_bounds(er).is_some_and(|r| r.0 == 300.0))
        .unwrap();
    s.selection = vec![b];
    let moving = vec![s.path(b)];
    // Snap to Objects on (the default): nothing lines up.
    assert!(s.snap_align(&moving).is_none());
    let mut v = ide_command::ViewSettings::of(&s.doc);
    v.objects_snap = false;
    s.set_view(v);
    let al = s.snap_align(&moving).expect("Snap Align on by default");
    let base = s.selection_bounds().unwrap();
    assert_eq!(base, [300.0, 70.0, 400.0, 130.0]);
    let at = |dx: f64| [base[0] + dx, base[1], base[2] + dx, base[3]];
    // To A's left edge from 3 px off; 5 px off stays.
    assert_eq!(al.align(at(-237.0), 4.0).0, (-3.0, 0.0));
    assert_eq!(al.align(at(-235.0), 4.0).0, (0.0, 0.0));
    // The stage's left edge.
    assert_eq!(al.align(at(-298.0), 4.0).0, (-2.0, 0.0));
    // Off: nothing to align to.
    let mut v = ide_command::ViewSettings::of(&s.doc);
    v.snap_align = false;
    s.set_view(v);
    assert!(s.snap_align(&moving).is_none());
}

/// A selection of pieces of raw shapes on two layers and a group is copied, cut, grouped, converted
/// and distributed whole, each in one step.
#[test]
fn mixed_selection_is_taken_whole() {
    let start = || {
        let (mut s, group) = two_layers();
        s.selection = vec![group];
        for (layer, p) in [(0, (380.0, 150.0)), (1, (100.0, 150.0))] {
            let f = ide_command::FramePath {
                timeline: TimelineRef::Scene(0),
                layer,
                keyframe: 0,
                group: Vec::new(),
            };
            let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
            let m = ide_command::merge_map(&s.doc, &f).unwrap();
            let part = ide_geom::select::pick(&m, (p.0 * k, p.1 * k), k).unwrap();
            s.parts.push((f, part));
        }
        s
    };
    let counts = |s: &Session| -> Vec<usize> {
        let tl = s.doc.timeline(&TimelineRef::Scene(0)).unwrap();
        (tl.layers.iter().flat_map(|l| l.iter()))
            .map(|l| {
                let f = l.frames.as_ref().unwrap().iter().next().unwrap();
                f.elements.as_ref().map_or(0, |e| e.iter().count())
            })
            .collect()
    };
    let mut s = start();
    let items = s.copy_selection().unwrap();
    let kinds: Vec<&str> = (items.iter())
        .map(|e| match e {
            PageElement::Shape(_) => "shape",
            PageElement::Group(_) => "group",
            _ => "other",
        })
        .collect();
    // The lower layer's shape, its group, the upper layer's shape.
    assert_eq!(kinds, ["shape", "group", "shape"]);
    let steps = s.history.done().len();
    s.delete_selection().unwrap();
    assert_eq!(counts(&s), [0, 0]);
    assert_eq!(s.history.done().len(), steps + 1);
    // Pasted: the shapes merge and stay selected.
    s.paste(&items, None).unwrap();
    assert_eq!(s.parts.len(), 1);
    assert_eq!(s.parts[0].1.sides.len(), 8);
    assert_eq!(s.selection.len(), 1);

    let mut s = start();
    let steps = s.history.done().len();
    s.group_selection().unwrap();
    assert_eq!((counts(&s), s.selection.len()), (vec![1, 1], 2));
    assert_eq!(s.history.done().len(), steps + 1);
    s.undo();
    assert_eq!(counts(&s), [1, 2]);

    let mut s = start();
    let steps = s.history.done().len();
    s.distribute_to_layers().unwrap();
    assert_eq!(counts(&s), [0, 1, 1, 1, 0]);
    assert_eq!(s.history.done().len(), steps + 1);
}

/// Properties on several text fields changes what was changed, not the rest.
#[test]
fn several_text_fields_keep_their_own() {
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             for (var i = 0; i < 2; i++) {\n\
               d.addNewText({left: 10, top: 10 + i * 50, right: 200, bottom: 40 + i * 50});\n\
               d.setTextString('t' + i);\n\
               d.setElementProperty('textType', i ? 'input' : 'dynamic');\n\
               d.selection[0].name = 'n' + i;\n\
               d.selectNone();\n\
             }",
    )
    .unwrap();
    s.select_all();
    let fields = |s: &Session| -> Vec<ide_command::text::Field> {
        (s.selection.iter())
            .filter_map(|er| match ide_command::element(&s.doc, &s.path(*er)) {
                Some(PageElement::Text(t)) => Some(ide_command::text::Field::of(t)),
                _ => None,
            })
            .collect()
    };
    let before = fields(&s);
    assert_eq!(before.len(), 2);
    let mut f = before[0].clone();
    f.border = true;
    s.text_field(&f);
    let after = fields(&s);
    for (a, b) in after.iter().zip(&before) {
        let mut b = b.clone();
        b.border = true;
        assert_eq!(*a, b);
    }
    assert_ne!(after[0].name, after[1].name);
    assert_ne!(after[0].kind, after[1].kind);
}

/// Step Forward leaves the old frame's selection behind.
#[test]
fn step_deselects() {
    let (mut s, group) = two_layers();
    s.run_jsfl("fl.getDocumentDOM().getTimeline().insertFrames(5, true);")
        .unwrap();
    s.selection = vec![group];
    s.step(1);
    assert!(s.selection.is_empty());
}

/// Snap Align on a raw shape's part: rectangle B's fill dragged up 28 px, its top 2 px from
/// instance A's, lines up with it; B itself is left out.
#[test]
fn snap_align_shape_parts() {
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.width = 500; d.height = 300;\n\
             d.setCustomStroke({style: 'noStroke'});\n\
             d.addNewRectangle({left: 0, top: 0, right: 100, bottom: 60}, 0);\n\
             d.selectAll(); d.convertToSymbol('graphic', 'Box', 'top left');\n\
             var a = d.selection[0]; a.x = 60; a.y = 150;\n\
             d.selectNone();\n\
             d.addNewRectangle({left: 300, top: 180, right: 400, bottom: 240}, 0);\n\
             d.selectNone();",
    )
    .unwrap();
    let mut v = ide_command::ViewSettings::of(&s.doc);
    v.objects_snap = false;
    s.set_view(v);
    let tl = s.current().timeline.clone();
    let shape = *s
        .renderer
        .selectable(&tl, 0)
        .iter()
        .find(|&&er| ide_command::is_merge_shape(&s.doc, &s.path(er)))
        .unwrap();
    assert!(s.pick_part(shape, (350.0, 210.0), 1.0, false, false));
    let (al, b) = s.parts_snap_align().unwrap();
    assert_eq!(b, [300.0, 180.0, 400.0, 240.0]);
    let (shift, guides) = al.align([300.0, 152.0, 400.0, 212.0], s.align_reach());
    assert_eq!(shift, (0.0, -2.0));
    assert!(!guides.is_empty());
}

/// A raw rectangle and a group on the lower layer, a raw rectangle on the upper one; the
/// group.
fn two_layers() -> (Session, ElementRef) {
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.setCustomStroke({style: 'noStroke'});\n\
             d.addNewRectangle({left: 200, top: 100, right: 280, bottom: 200}, 0);\n\
             d.selectAll();\n\
             d.group();\n\
             d.selectNone();\n\
             d.addNewRectangle({left: 60, top: 100, right: 140, bottom: 200}, 0);\n\
             d.selectNone();\n\
             d.getTimeline().addNewLayer('top');\n\
             d.addNewRectangle({left: 340, top: 100, right: 420, bottom: 200}, 0);\n\
             d.selectNone();",
    )
    .unwrap();
    let tl = s.current().timeline.clone();
    let merges: Vec<ElementRef> = s
        .renderer
        .selectable(&tl, 0)
        .into_iter()
        .filter(|&er| ide_command::is_merge_shape(&s.doc, &s.path(er)))
        .collect();
    assert_eq!(merges.len(), 2);
    let group = s
        .renderer
        .selectable(&tl, 0)
        .into_iter()
        .find(|&er| !ide_command::is_merge_shape(&s.doc, &s.path(er)))
        .unwrap();
    (s, group)
}

/// Parts of shapes on two layers selected together (as a marquee takes them), with a group: moved
/// together in one step, deleted together.
#[test]
fn parts_on_two_layers() {
    let (mut s, group) = two_layers();
    let tl = s.current().timeline.clone();
    let merges: Vec<ElementRef> = s
        .renderer
        .selectable(&tl, 0)
        .into_iter()
        .filter(|&er| ide_command::is_merge_shape(&s.doc, &s.path(er)))
        .collect();
    // The lower halves of everything, as the marquee would take them.
    s.selection = vec![group];
    let box_ = [
        (0.0, 150.0),
        (500.0, 150.0),
        (500.0, 250.0),
        (0.0, 250.0),
        (0.0, 150.0),
    ];
    for er in &merges {
        assert!(s.lasso_on(s.frame_of(*er), &box_, true));
    }
    assert_eq!(s.parts.len(), 2);
    assert_eq!(s.selection, vec![group]);
    let filled = |s: &Session, er: ElementRef, p: (f64, f64)| {
        let m = ide_command::merge_map(&s.doc, &s.frame_of(er)).unwrap();
        let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
        ide_geom::ops::fill_at(&m, &m.faces(), (p.0 * k, p.1 * k)) != 0
    };
    // Both layers' lower halves move down 100; the upper halves stay.
    s.move_selection(0.0, 100.0);
    // The raw rectangles' middles (one on each layer).
    let xs = [100.0, 380.0];
    let mut moved = 0;
    for &er in &merges {
        for &x in &xs {
            if filled(&s, er, (x, 280.0)) {
                moved += 1;
                assert!(filled(&s, er, (x, 120.0)), "upper half left at {x}");
            }
        }
    }
    assert_eq!(moved, 2, "both layers' parts moved");
    assert_eq!(s.parts.len(), 2, "still selected where they landed");
    s.undo();
    for &er in &merges {
        for &x in &xs {
            assert!(!filled(&s, er, (x, 280.0)));
        }
    }
}

/// 9-slice scaling: Symbol Properties turns the guides on (a quarter in from the
/// content's edges, strokes included), the guides can be moved, and an instance of
/// the symbol opens on its own rather than in place.
#[test]
fn nine_slice_guides() {
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.setCustomStroke({style: 'noStroke'});\n\
             d.addNewRectangle({left: 10, top: 20, right: 110, bottom: 60}, 0);\n\
             d.selectAll();\n\
             d.convertToSymbol('movie clip', 'Box', 'top left');",
    )
    .unwrap();
    let link = ide_command::library::ConvertLinkage {
        export_in_first_frame: true,
        ..Default::default()
    };
    let t = TimelineRef::Symbol("Box".into());
    let b = s.renderer.timeline_bounds(&t, 0, true).unwrap();
    let grid = Some(Some(ide_command::library::default_scale_grid(b)));
    s.library_action(LibraryAction::Properties(
        "Box".into(),
        ide_command::symbol::Kind::MovieClip,
        link,
        grid,
    ))
    .unwrap();
    assert_eq!(
        ide_command::library::scale_grid(&s.doc, "Box"),
        Some([25.0, 10.0, 75.0, 30.0])
    );
    // Double-clicking the instance opens the symbol on its own.
    let er = s.renderer.selectable(&s.current().timeline.clone(), 0)[0];
    assert!(s.edit_in_place(er));
    assert!(s.in_place().is_none());
    assert_eq!(
        s.scale_grid(),
        Some(("Box".into(), [25.0, 10.0, 75.0, 30.0]))
    );
    s.library_action(LibraryAction::ScaleGrid(
        "Box".into(),
        [20.0, 10.0, 75.0, 30.0],
    ))
    .unwrap();
    assert_eq!(s.scale_grid().unwrap().1, [20.0, 10.0, 75.0, 30.0]);
    s.undo();
    assert_eq!(s.scale_grid().unwrap().1, [25.0, 10.0, 75.0, 30.0]);
}

/// Modify ▸ Combine Objects ▸ Delete Envelope, as legacy 5.5 does it: a drawing object goes back to
/// what it was before its first envelope or distortion, where it has been moved and scaled to
/// since, in its present stroke; a copy, a raw shape and an object never bent have none; Undo
/// brings it back.
#[test]
fn delete_envelope_as_legacy() {
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.run_jsfl(
        "var d = fl.getDocumentDOM(); fl.objectDrawingMode = true;\n\
             d.setCustomStroke({style: 'solid', thickness: 2, color: '#000000'});\n\
             d.addNewRectangle({left: 20, top: 40, right: 100, bottom: 100}, 0);\n\
             fl.objectDrawingMode = false;",
    )
    .unwrap();
    let er = |element| ElementRef {
        layer: 0,
        keyframe: 0,
        element,
    };
    let shape = |s: &Session, k| match ide_command::element(&s.doc, &s.path(er(k))) {
        Some(PageElement::Shape(x)) => x.clone(),
        _ => panic!("no shape"),
    };
    let edges = |s: &Session, k| shape(s, k).edges;
    let matrix = |s: &Session, k| {
        (shape(s, k).matrix.and_then(|w| w.get().map(|m| m.values())))
            .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
    };
    let bend = |s: &mut Session, k: usize, by: (f64, f64)| {
        let path = s.path(er(k));
        let b = ide_command::transform::envelope_box(&s.doc, &path).unwrap();
        let env = ide_geom::ops::envelope_move(&ide_geom::ops::envelope_of(b), k + 2, by);
        let c = ide_command::transform::envelope(&path, &shape(s, k), b, &env);
        s.edit("Envelope", c).unwrap();
    };
    s.selection = vec![er(0)];
    let before = edges(&s, 0);
    assert!(!s.has_envelope());
    bend(&mut s, 0, (0.0, -20.0));
    assert!(s.has_envelope() && edges(&s, 0) != before);
    s.delete_envelope().unwrap();
    assert!(edges(&s, 0) == before && !s.has_envelope());
    assert_eq!(s.history.done().last().unwrap().label, "Delete Envelope");
    s.undo();
    s.selection = vec![er(0)];
    assert!(s.has_envelope() && edges(&s, 0) != before);

    // Moved, scaled and stroked since; enveloped again; distorted.
    s.move_selection(30.0, 20.0);
    s.transform_selection(ide_command::transform::Op::Scale(1.5, 0.5))
        .unwrap();
    let here = matrix(&s, 0);
    assert!((here[0], here[3]) == (1.5, 0.5));
    bend(&mut s, 0, (4.0, 10.0));
    let (x0, y0, x1, y1) = ide_command::transform::envelope_box(&s.doc, &s.path(er(0))).unwrap();
    s.distort_selection([(x0 - 9.0, y0), (x1, y0), (x1, y1), (x0, y1)])
        .unwrap();
    let bent = edges(&s, 0);
    s.run_jsfl("fl.getDocumentDOM().setStrokeSize(6);").unwrap();
    s.selection = vec![er(0)];
    assert!(edges(&s, 0) == bent && s.has_envelope());

    // A copy has none, nor has one drawn later.
    s.run_jsfl("fl.getDocumentDOM().duplicateSelection();")
        .unwrap();
    s.selection = vec![er(1)];
    assert!(!s.has_envelope());
    s.undo();
    s.selection = vec![er(0)];
    s.copy_selection().unwrap().iter().for_each(|e| {
        assert!(matches!(e, PageElement::Shape(x) if x.unbent.is_none()));
    });

    // A script's.
    s.run_jsfl(
            "var d = fl.getDocumentDOM(); d.selection = [d.getTimeline().layers[0].frames[0].elements[0]];\n\
             fl.trace(d.deleteEnvelope() + ' ' + d.deleteEnvelope());",
        )
        .unwrap();
    assert!(edges(&s, 0) == before);
    assert_eq!(matrix(&s, 0), here);
    let weight = format!("{:?}", shape(&s, 0).strokes);
    assert!(weight.contains("weight: Some(6.0)"), "{weight}");
    // Nothing of it is saved.
    bend(&mut s, 0, (0.0, -20.0));
    let x = ide_model::XmlNode::to_xml(&shape(&s, 0));
    let again = <ide_model::Shape as ide_model::XmlNode>::from_xml(&x);
    assert!(again.unbent.is_none() && again.edges == edges(&s, 0));
}

/// The stage with onion skin: the frames around the playhead drawn faded under it,
/// locked layers left out, outlines in the layer's colour; with Edit Multiple Frames
/// their elements are hit, selected by Select All and moved together.
#[test]
fn onion_skin_draws_and_edits() {
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.run_jsfl(
            "var d = fl.getDocumentDOM(), tl = d.getTimeline();\n\
             d.setCustomStroke({style: 'noStroke'});\n\
             d.setCustomFill({color: '#0000FF'});\n\
             for (var i = 0; i < 3; i++) {\n\
               if (i) { tl.insertBlankKeyframe(i); tl.currentFrame = i; }\n\
               d.addNewRectangle({left: 10 + 60 * i, top: 10, right: 50 + 60 * i, bottom: 50}, 0);\n\
             }",
        )
        .unwrap();
    s.set_frame(1);
    let view = ide_render::View {
        width: 200,
        height: 60,
        zoom: 1.0,
        origin: (0.0, 0.0),
        aa_n: 4,
        background: ide_render::Rgba::new(255, 255, 255, 255),
        stage: None,
        matrix: ide_render::IDENTITY,
        grid: None,
        pixel_grid: None,
    };
    let tl = s.current().timeline.clone();
    let px = |img: &ide_render::Image, x: usize, y: usize| img.argb[y * 200 + x] & 0xFF_FFFF;
    let render = |s: &mut Session| {
        let (shown, edit) = s.onion_frames();
        s.renderer.onion = (!shown.is_empty()).then(|| ide_render::Onion {
            timeline: tl.clone(),
            frames: shown,
            outlines: s.onion.outlines,
            multiple: s.onion.multiple,
        });
        s.renderer.edit_frames = (edit.len() > 1).then(|| (tl.clone(), edit));
        s.renderer.render(&tl, 1, &view)
    };
    let off = render(&mut s);
    assert_eq!(px(&off, 30, 30), 0xFF_FFFF);
    assert_eq!(px(&off, 90, 30), 0x00_00FF);
    s.onion.on = true;
    let on = render(&mut s);
    // Frame 0 faintest (the first of three), frame 2 strongest; the current one in full.
    let blue = |v: u32| 255 - (v >> 16 & 0xFF);
    assert!(
        (blue(px(&on, 30, 30)) as f64 - 53.0 / 256.0 * 255.0).abs() < 2.0,
        "{:06x}",
        px(&on, 30, 30)
    );
    assert!(
        (blue(px(&on, 150, 30)) as f64 - 96.0 / 256.0 * 255.0).abs() < 2.0,
        "{:06x}",
        px(&on, 150, 30)
    );
    assert_eq!(px(&on, 90, 30), 0x00_00FF);
    // Locked layers aren't onion-skinned.
    s.layer_action(LayerAction::Set(0, ide_command::layers::Prop::Locked(true)))
        .unwrap();
    let locked = render(&mut s);
    assert_eq!(px(&locked, 30, 30), 0xFF_FFFF);
    s.layer_action(LayerAction::Set(
        0,
        ide_command::layers::Prop::Locked(false),
    ))
    .unwrap();
    // Outlines: the layer's colour on the edge, nothing inside.
    s.onion.on = false;
    s.onion.outlines = true;
    let out = render(&mut s);
    assert_eq!(px(&out, 30, 30), 0xFF_FFFF);
    let edge = px(&out, 10, 30);
    assert!(
        edge != 0xFF_FFFF && edge >> 8 & 0xFF > edge & 0xFF,
        "{edge:06x}"
    );
    // Edit Multiple Frames: the other frames' rectangles are hit, selected and moved.
    s.onion.outlines = false;
    s.onion.multiple = true;
    render(&mut s);
    let er = s
        .renderer
        .hit(&tl, 1, &view, (30.0, 30.0))
        .expect("frame 0's rectangle");
    assert_eq!(er.keyframe, 0);
    s.select_all();
    assert_eq!(s.parts.len(), 3, "raw shapes, as their parts");
    s.move_selection(0.0, 5.0);
    render(&mut s);
    for x in [30.0, 90.0, 150.0] {
        let r = s
            .renderer
            .hit(&tl, 1, &view, (x, 53.0))
            .expect("moved down");
        let f = s.frame_of(r);
        assert!(s.parts.iter().any(|(g, _)| *g == f));
    }
}

/// While the selection is dragged the stage draws it moved (`Renderer::moving`), the
/// document unchanged until the drop.
#[test]
fn dragged_selection_draws_moved() {
    let mut s = session();
    let view = ide_render::View {
        width: 200,
        height: 200,
        zoom: 1.0,
        origin: (0.0, 0.0),
        aa_n: 4,
        background: ide_render::Rgba::new(255, 255, 255, 255),
        stage: None,
        matrix: ide_render::IDENTITY,
        grid: None,
        pixel_grid: None,
    };
    let tl = s.current().timeline.clone();
    let er = s.renderer.hit(&tl, 0, &view, (50.0, 50.0)).expect("hit");
    let white = |img: &ide_render::Image, x: usize, y: usize| {
        img.argb[y * 200 + x] & 0xFF_FFFF == 0xFF_FFFF
    };
    let still = s.renderer.render(&tl, 0, &view);
    assert!(!white(&still, 20, 50) && white(&still, 140, 50));
    s.renderer.moving = Some(ide_render::Moving {
        timeline: tl.clone(),
        elements: vec![er],
        by: (60.0, 0.0),
    });
    let moved = s.renderer.render(&tl, 0, &view);
    assert!(white(&moved, 20, 50) && !white(&moved, 140, 50));
    assert!(!s.dirty);
    // Bounds and hits stay with the document.
    let r = s.renderer.element_rect(&tl, 0, er, &view).unwrap();
    assert!(r.0.abs() < 0.5, "{r:?}");
}

/// A text field's selection box is its whole box with the 2-pixel gutter, not just the
/// rendered text (a big dynamic field holding a short word).
#[test]
fn text_field_bounds_are_its_box() {
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.text_tool.field.kind = ide_command::text::Kind::Dynamic;
    s.text_new((20.0, 30.0), Some(300.0)).unwrap();
    s.text_type("Hi");
    s.text_set_size(300.0, Some(200.0));
    s.text_end();
    let er = s.selection[0];
    let view = ide_render::View {
        width: 400,
        height: 400,
        zoom: 2.0,
        origin: (10.0, 10.0),
        aa_n: 4,
        background: ide_render::Rgba::new(255, 255, 255, 255),
        stage: None,
        matrix: ide_render::IDENTITY,
        grid: None,
        pixel_grid: None,
    };
    let tl = s.current().timeline.clone();
    let r = s.renderer.element_rect(&tl, 0, er, &view).unwrap();
    let want = (20.0, 40.0, 628.0, 448.0);
    assert!(
        [r.0 - want.0, r.1 - want.1, r.2 - want.2, r.3 - want.3]
            .iter()
            .all(|d| d.abs() < 0.01),
        "{r:?}"
    );
}

/// The Pencil as the stage uses it: a dragged path becomes a stroke on the frame.
#[test]
fn pencil_draws_a_stroke() {
    for mode in [PencilMode::Straighten, PencilMode::Smooth, PencilMode::Ink] {
        let mut s = Session::new("t".into(), Document::new_blank("t"), None);
        s.tool = Tool::Pencil;
        s.pencil_mode = mode;
        let path: Vec<(f64, f64)> = (0..60)
            .map(|i| {
                (
                    100.0 + i as f64 * 3.0,
                    100.0 + (i as f64 / 8.0).sin() * 30.0,
                )
            })
            .collect();
        s.freehand(&path).unwrap();
        let frame = s.draw_frame().unwrap();
        let map = ide_command::merge_map(&s.doc, &frame).expect("a shape on the frame");
        assert!(map.edges.iter().all(|e| e.stroke != 0), "{mode:?}");
        assert!(!map.edges.is_empty(), "{mode:?}");
    }
}

/// The Pen: an open path is a stroke; a closed one is filled too; undo removes it.
#[test]
fn pen_draws_open_and_closed_paths() {
    use ide_geom::pen::Anchor;
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    let original = s.fla_bytes();
    s.tool = Tool::Pen;
    let open = [
        Anchor::corner((50.0, 50.0)),
        Anchor::smooth((150.0, 50.0), (180.0, 90.0)),
        Anchor::corner((150.0, 150.0)),
    ];
    s.pen(&open, false).unwrap();
    let frame = s.draw_frame().unwrap();
    let map = ide_command::merge_map(&s.doc, &frame).expect("a shape");
    assert!(
        map.edges
            .iter()
            .all(|e| e.stroke != 0 && e.fill0 == 0 && e.fill1 == 0)
    );
    assert!(map.edges.iter().any(|e| e.seg.ctrl.is_some()));
    s.undo().unwrap();
    assert_eq!(s.fla_bytes(), original);
    // Closed, away from the first: filled.
    let closed = [
        Anchor::corner((300.0, 50.0)),
        Anchor::corner((400.0, 50.0)),
        Anchor::corner((350.0, 150.0)),
    ];
    s.pen(&closed, true).unwrap();
    let map = ide_command::merge_map(&s.doc, &frame).expect("a shape");
    assert!(map.edges.iter().any(|e| e.fill0 != 0 || e.fill1 != 0));
    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
    let faces = map.faces();
    assert_ne!(
        ide_geom::ops::fill_at(&map, &faces, (350.0 * k, 90.0 * k)),
        0
    );
}

/// The Subselection tool with two anchors selected: both move by a drag or the arrow keys, one
/// "Move Point" step each; Delete takes them and every line ending there, and the fill no longer
/// closed, as one "Pen" step.
#[test]
fn subselection_moves_and_deletes_several_anchors() {
    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
    let px = |p: ide_geom::Pt| (p.x as f64 / k, p.y as f64 / k);
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    // 100 × 80 at (100, 120), filled and stroked, as in the probe.
    s.draw_shape(
        "Rectangle",
        &ide_geom::ops::rect(2000, 2400, 4000, 4000, 1, 1),
    )
    .unwrap();
    let frame = s.draw_frame().unwrap();
    let i = ide_command::frame_elements(&s.doc, &frame)
        .unwrap()
        .iter()
        .position(|e| matches!(e, PageElement::Shape(_)))
        .unwrap();
    let path = ide_command::ElementPath {
        timeline: frame.timeline.clone(),
        layer: frame.layer,
        keyframe: frame.keyframe,
        element: vec![i],
    };
    let pt = |x: f64, y: f64| ide_geom::Pt::new((x * k) as i64, (y * k) as i64);
    s.subsel = Some((path.clone(), Some(pt(100.0, 120.0))));
    s.subsel_more = vec![pt(200.0, 120.0)];
    s.move_anchors((0.0, -20.0)).unwrap();
    s.move_anchors((0.0, 3.0)).unwrap();
    assert_eq!(s.history.done().last().unwrap().label, "Move Point");
    let map = ide_command::merge_map(&s.doc, &frame).unwrap();
    let ends: std::collections::BTreeSet<(i64, i64)> = map
        .edges
        .iter()
        .flat_map(|e| [px(e.seg.from), px(e.seg.to)])
        .map(|(x, y)| (x.round() as i64, y.round() as i64))
        .collect();
    assert_eq!(
        ends,
        [(100, 103), (200, 103), (100, 200), (200, 200)]
            .into_iter()
            .collect()
    );
    assert_eq!(s.subsel_anchors(), [pt(100.0, 103.0), pt(200.0, 103.0)]);
    // Delete: only the bottom line is left, its fill gone.
    s.delete_anchors().unwrap();
    assert_eq!(s.history.done().last().unwrap().label, "Pen");
    let map = ide_command::merge_map(&s.doc, &frame).unwrap();
    assert_eq!(map.edges.len(), 1, "{map:?}");
    let e = &map.edges[0];
    assert!(e.stroke != 0 && e.fill0 == 0 && e.fill1 == 0, "{e:?}");
}

/// The Eraser's icon double-clicked: the current frame of every unlocked, shown layer emptied, the
/// rest kept, one "Eraser" step.
#[test]
fn erase_all_spares_locked_and_hidden_layers() {
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.draw_shape("Rectangle", &ide_geom::ops::rect(0, 0, 2000, 1000, 1, 1))
        .unwrap();
    // Three layers, each with the shape: 0 kept as is, 1 locked, 2 hidden.
    {
        let doc = Arc::make_mut(&mut s.doc);
        let tl = doc
            .dom
            .timelines
            .as_mut()
            .unwrap()
            .iter_mut()
            .next()
            .unwrap();
        let layers = tl.layers.as_mut().unwrap();
        let first = layers.iter().next().unwrap().clone();
        let mut locked = first.clone();
        locked.locked = Some(true);
        let mut hidden = first.clone();
        hidden.visible = Some(false);
        layers.push(locked);
        layers.push(hidden);
    }
    s.renderer = ide_render::Renderer::new(Arc::clone(&s.doc));
    let count = |s: &Session| -> Vec<usize> {
        s.timeline()
            .unwrap()
            .layers
            .iter()
            .flat_map(|l| l.iter())
            .map(|l| {
                l.frames
                    .iter()
                    .flat_map(|f| f.iter())
                    .next()
                    .and_then(|f| f.elements.as_ref())
                    .map_or(0, |e| e.items.len())
            })
            .collect()
    };
    assert_eq!(count(&s), [1, 1, 1]);
    s.erase_all().unwrap();
    assert_eq!(count(&s), [0, 1, 1]);
    assert_eq!(s.history.done().last().unwrap().label, "Eraser");
}

/// Properties ▸ POSITION AND SIZE on a raw shape: its bounds without strokes; W scales it about its
/// left and top ("Scale"), X moves it ("Move").
#[test]
fn raw_shape_position_and_size() {
    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.draw_shape(
        "Rectangle",
        &ide_geom::ops::rect(2000, 1000, 6000, 2000, 1, 1),
    )
    .unwrap();
    let frame = s.draw_frame().unwrap();
    let map = ide_command::merge_map(&s.doc, &frame).unwrap();
    let part = ide_geom::select::pick_all(&map, (150.0 * k, 75.0 * k), 2.0 * k).unwrap();
    s.parts = vec![(frame.clone(), part)];
    let b = s.parts_bounds().unwrap();
    assert_eq!(b, (100.0, 50.0, 300.0, 100.0), "no stroke widths");
    assert_eq!(s.mixed_bounds(), Some(b));
    s.scale_parts(0.5, 1.0, (b.0, b.1)).unwrap();
    assert_eq!(s.history.done().last().unwrap().label, "Scale");
    assert_eq!(s.parts_bounds().unwrap(), (100.0, 50.0, 200.0, 100.0));
    s.move_selection(10.0, 0.0);
    assert_eq!(s.history.done().last().unwrap().label, "Move");
    assert_eq!(s.parts_bounds().unwrap(), (110.0, 50.0, 210.0, 100.0));
}

/// Tab / Shift-Tab: elements in stacking order, raw shapes skipped, wrapping; from nothing the
/// first / last.
#[test]
fn tab_selects_the_next_object() {
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.addNewRectangle({left: 0, top: 0, right: 80, bottom: 60}, 0);\n\
             d.selectAll();\n\
             d.convertToSymbol('movie clip', 'Box', 'top left');\n\
             d.selectNone();\n\
             d.addNewRectangle({left: 40, top: 100, right: 120, bottom: 140}, 0);\n\
             d.addNewText({left: 340, top: 50, right: 440, bottom: 70}, 'Hello');\n\
             d.library.addItemToDocument({x: 150, y: 130}, 'Box');",
    )
    .unwrap();
    s.selection.clear();
    let kind = |s: &Session| match ide_command::element(&s.doc, &s.path(s.selection[0])) {
        Some(e @ ide_model::PageElement::SymbolInstance(_)) => {
            format!("inst {:?}", ide_command::element_matrix(e).map(|m| m[4]))
        }
        Some(ide_model::PageElement::Text(_)) => "text".to_owned(),
        other => format!("{other:?}"),
    };
    let mut seen = Vec::new();
    for _ in 0..4 {
        s.tab_select(false);
        assert_eq!(s.selection.len(), 1);
        seen.push(kind(&s));
    }
    assert_eq!(seen[0], seen[3], "wraps: {seen:?}");
    assert!(
        seen.iter().all(|k| k.starts_with("inst") || k == "text"),
        "{seen:?}"
    );
    s.tab_select(true);
    assert_eq!(kind(&s), seen[2]);
    s.selection.clear();
    s.tab_select(true);
    assert_eq!(kind(&s), seen[2], "Shift-Tab from nothing: the last");
}

/// A Shift drag with the Pencil, Brush or Eraser ends as a straight two-point path: each tool takes
/// it.
#[test]
fn freehand_straight_two_points() {
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.draw_shape("Rectangle", &ide_geom::ops::rect(0, 1000, 4000, 3000, 1, 1))
        .unwrap();
    for (tool, label) in [
        (Tool::Pencil, "Pencil"),
        (Tool::Brush, "Brush"),
        (Tool::Eraser, "Eraser"),
    ] {
        s.tool = tool;
        let n = s.history.done().len();
        s.freehand(&[(20.0, 80.0), (160.0, 80.0)]).unwrap();
        assert_eq!(s.history.done().len(), n + 1, "{label}");
        assert_eq!(s.history.done().last().unwrap().label, label);
    }
}

/// Style ▸ Hairline: saved `weight="0.05" solidStyle="hairline"`, read back as a hairline.
#[test]
fn hairline_stroke() {
    use ide_command::restyle::Change;
    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.draw_shape("Rectangle", &ide_geom::ops::rect(0, 0, 2000, 1000, 1, 1))
        .unwrap();
    let frame = s.draw_frame().unwrap();
    let map = ide_command::merge_map(&s.doc, &frame).unwrap();
    let part = ide_geom::select::pick_all(&map, (50.0 * k, 25.0 * k), 2.0 * k).unwrap();
    s.parts = vec![(frame.clone(), part)];
    let mut pen = s.part_paints().1.unwrap();
    pen.more.hairline = true;
    pen.weight = ide_geom::xfl::HAIRLINE_WEIGHT;
    s.restyle_parts(
        &Change::Keep,
        &Change::Set(pen.clone()),
        "Stroke Style",
        false,
    )
    .unwrap();
    assert!(s.part_paints().1.unwrap().more.hairline);
    let x = ide_xfl::XflFiles::from_zip(&s.fla_bytes()).unwrap();
    let dom = String::from_utf8_lossy(x.get("DOMDocument.xml").unwrap()).into_owned();
    assert!(
        dom.contains(r#"weight="0.05" solidStyle="hairline""#),
        "{dom}"
    );
}

/// Optimize Curves' totals: the curves before and after, one step "Optimize Curves"; strength 0
/// reports 0 after.
#[test]
fn optimize_curves_totals() {
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.draw_shape("Oval", &ide_geom::ops::oval(0, 0, 4000, 2000, 1, 1))
        .unwrap();
    s.select_all();
    let op = |strength| ide_command::ShapeOp::Optimize {
        strength,
        multiple: true,
    };
    // A lone oval stays as it is, still a step.
    assert_eq!(s.optimize_curves(op(100.0)).unwrap(), (8, 8));
    assert_eq!(s.history.done().last().unwrap().label, "Optimize Curves");
    // Two ovals merged: cubics between the crossings and extremes.
    s.draw_shape("Oval", &ide_geom::ops::oval(3000, 1000, 6000, 4000, 1, 1))
        .unwrap();
    s.select_all();
    let (before, after) = s.optimize_curves(op(100.0)).unwrap();
    assert!(before > 8, "{before}");
    // Each fitted cubic one curve, not its quadratic edges.
    let f = s.draw_frame().unwrap();
    let edges = ide_command::merge_map(&s.doc, &f).unwrap().edges.len();
    assert!(after > 0 && after < edges, "{after} of {edges}");
    assert_eq!(s.history.done().last().unwrap().label, "Optimize Curves");
    s.select_all();
    let (b0, a0) = s.optimize_curves(op(0.0)).unwrap();
    assert_eq!((b0 > 0, a0), (true, 0));
    assert_eq!(
        crate::optimize_totals(17, 10),
        "The original shapes had 17 curves.\n\nThe optimized shape has 10 curves.\n\n\
             This is a 41% reduction."
    );
}

/// The Mixed inspector: instance settings and W / H on several instances, one step each; a tint is
/// "Instance Tint"; Export as Bitmap's background.
#[test]
fn mixed_instances_and_bitmap_background() {
    use ide_command::symbol::InstanceProp as P;
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.run_jsfl(
        "var d = fl.getDocumentDOM();\n\
             d.addNewRectangle({left: 50, top: 50, right: 150, bottom: 120}, 0);\n\
             d.selectAll();\n\
             d.convertToSymbol('movie clip', 'mc', 'top left');\n\
             d.library.addItemToDocument({x: 300, y: 200}, 'mc');",
    )
    .unwrap();
    s.select_all();
    assert_eq!(s.selection.len(), 2);
    let insts = |s: &Session| -> Vec<ide_model::SymbolInstance> {
        s.selection
            .iter()
            .filter_map(|er| match ide_command::element(&s.doc, &s.path(*er)) {
                Some(ide_model::PageElement::SymbolInstance(i)) => Some(i.clone()),
                _ => None,
            })
            .collect()
    };
    let steps = s.history.done().len();
    s.set_instance(P::Behavior("button".into())).unwrap();
    assert_eq!(s.history.done().len(), steps + 1, "one step for both");
    assert!(
        insts(&s)
            .iter()
            .all(|i| i.symbol_type.as_deref() == Some("button"))
    );
    let b = s.mixed_bounds().unwrap();
    assert_eq!((b.0, b.1), (50.0, 50.0));
    s.scale_selection_from_top_left(0.5, 0.5).unwrap();
    assert_eq!(s.history.done().last().unwrap().label, "Scale");
    let a = s.mixed_bounds().unwrap();
    assert!(
        (a.0 - 50.0).abs() < 0.05 && (a.1 - 50.0).abs() < 0.05,
        "{a:?}"
    );
    assert!(((a.2 - a.0) - (b.2 - b.0) / 2.0).abs() < 0.1, "{a:?} {b:?}");
    s.set_color_effect(ide_command::color_effect::Effect::Tint(
        "#FF66CC".into(),
        50.0,
    ))
    .unwrap();
    assert_eq!(s.history.done().last().unwrap().label, "Instance Tint");
    // Export as Bitmap, Opaque, red; Original drops the background.
    s.selection.truncate(1);
    s.set_instance(P::Render("export".into())).unwrap();
    s.set_instance(P::Opaque(true)).unwrap();
    assert_eq!(
        s.history.done().last().unwrap().label,
        "Bitmap Render Background"
    );
    s.set_instance(P::Matte("#ff0000".into())).unwrap();
    assert_eq!(s.history.done().last().unwrap().label, "Background Color");
    let i = insts(&s).remove(0);
    assert_eq!((i.bits32, i.matte()), (Some(false), "#FF0000".to_owned()));
    let x = ide_xfl::XflFiles::from_zip(&s.fla_bytes()).unwrap();
    let dom = String::from_utf8_lossy(x.get("DOMDocument.xml").unwrap()).into_owned();
    assert!(
        dom.contains(r#"exportAsBitmap="true" bits32="false""#),
        "{dom}"
    );
    assert!(dom.contains(r##"<MatteColor color="#FF0000"/>"##), "{dom}");
    s.set_instance(P::Matte("#FFFFFF".into())).unwrap();
    assert!(insts(&s)[0].matte_color.is_none(), "white: none");
    s.set_instance(P::Render("none".into())).unwrap();
    assert_eq!(insts(&s)[0].bits32, None);
}

/// Properties' Fill and Stroke on a raw shape selection: the clicked stroke takes the
/// new stroke (Scale, Hinting, Miter too), the clicked fill the
/// new colour; the rest of the shape keeps its own.
#[test]
fn restyle_selected_parts() {
    use ide_command::restyle::Change;
    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.draw_shape("Rectangle", &ide_geom::ops::rect(0, 0, 2000, 1000, 1, 1))
        .unwrap();
    let frame = s.draw_frame().unwrap();
    let map = ide_command::merge_map(&s.doc, &frame).unwrap();
    // The top edge's stroke.
    let part = ide_geom::select::pick(&map, (50.0 * k, 0.0), 2.0 * k).unwrap();
    assert!(
        !part.strokes.is_empty() && part.sides.is_empty(),
        "{part:?}"
    );
    s.parts = vec![(frame.clone(), part)];
    let (_, pen) = s.part_paints();
    let mut pen = pen.unwrap();
    pen.weight = 4.0;
    pen.joints = Some("miter".into());
    pen.more = ide_geom::xfl::PenMore {
        scale: Some("none".into()),
        hinting: true,
        miter: Some(5.0),
        sharp: false,
        hairline: false,
    };
    s.restyle_parts(&Change::Keep, &Change::Set(pen.clone()), "Stroke", false)
        .unwrap();
    assert_eq!(s.part_paints().1.as_ref(), Some(&pen));
    // Saved as legacy 5.5 saves it: no scaleMode for None, pixelHinting after weight.
    let x = ide_xfl::XflFiles::from_zip(&s.fla_bytes()).unwrap();
    let xml = String::from_utf8(x.get("DOMDocument.xml").unwrap().to_vec()).unwrap();
    assert!(
        xml.contains(
            r#"<SolidStroke weight="4" pixelHinting="true" joints="miter" miterLimit="5">"#
        ),
        "{xml}"
    );
    // The fill.
    let map = ide_command::merge_map(&s.doc, &frame).unwrap();
    let part = ide_geom::select::pick(&map, (50.0 * k, 25.0 * k), 2.0 * k).unwrap();
    s.parts = vec![(frame.clone(), part)];
    s.restyle_parts(
        &Change::Set(ide_geom::xfl::Paint::solid("#00FF00")),
        &Change::Keep,
        "Fill",
        false,
    )
    .unwrap();
    assert_eq!(s.part_paints().0.unwrap().color, "#00FF00");
}

/// The Selection tool reshapes the raw shape where it isn't selected: a point on an edge bends it
/// (control by twice the drag at the middle), a corner moves with its lines straight, Option pulls
/// out a new corner; Option-drag of a selection moves a copy.
#[test]
fn selection_tool_reshapes_and_copies() {
    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
    let px = |p: ide_geom::Pt| (p.x as f64 / k, p.y as f64 / k);
    let fresh = || {
        let mut s = Session::new("t".into(), Document::new_blank("t"), None);
        // 100 × 50 px, filled and stroked.
        s.draw_shape("Rectangle", &ide_geom::ops::rect(0, 0, 2000, 1000, 1, 1))
            .unwrap();
        let frame = s.draw_frame().unwrap();
        let i = ide_command::frame_elements(&s.doc, &frame)
            .unwrap()
            .iter()
            .position(|e| matches!(e, PageElement::Shape(_)))
            .unwrap();
        let er = ElementRef {
            layer: frame.layer,
            keyframe: frame.keyframe,
            element: i,
        };
        (s, frame, er)
    };
    let reach = 4.0 * k;
    // Bend the top edge's middle up 20 px: its control at y = −40.
    let (mut s, frame, er) = fresh();
    let g = s.reshape_grab(er, (50.0, 0.0), reach).unwrap();
    assert!(matches!(g, ide_geom::select::Grab::Edge(..)), "{g:?}");
    s.reshape_drag(er, g, (50.0, 0.0), (50.0, -20.0), false)
        .unwrap();
    assert_eq!(s.history.done().last().unwrap().label, "Reshape");
    let map = ide_command::merge_map(&s.doc, &frame).unwrap();
    assert!(
        map.edges
            .iter()
            .any(|e| e.seg.ctrl.map(px) == Some((50.0, -40.0)) && e.stroke != 0),
        "{map:?}"
    );
    // The fill follows the bent edge.
    let faces = map.faces();
    assert_ne!(
        ide_geom::ops::fill_at(&map, &faces, (50.0 * k, -10.0 * k)),
        0
    );
    // A corner moved: the lines meeting there stay straight.
    let (mut s, frame, er) = fresh();
    let g = s.reshape_grab(er, (100.0, 50.0), reach).unwrap();
    assert!(matches!(g, ide_geom::select::Grab::Corner(_)), "{g:?}");
    s.reshape_drag(er, g, (100.0, 50.0), (110.0, 60.0), false)
        .unwrap();
    let map = ide_command::merge_map(&s.doc, &frame).unwrap();
    let at: Vec<_> = map
        .edges
        .iter()
        .filter(|e| px(e.seg.from) == (110.0, 60.0) || px(e.seg.to) == (110.0, 60.0))
        .collect();
    assert!(
        !at.is_empty() && at.iter().all(|e| e.seg.ctrl.is_none()),
        "{map:?}"
    );
    // Option: a new corner at the top edge's middle, pulled up 20.
    let (mut s, frame, er) = fresh();
    let g = s.reshape_grab(er, (50.0, 0.0), reach).unwrap();
    s.reshape_drag(er, g, (50.0, 0.0), (50.0, -20.0), true)
        .unwrap();
    let map = ide_command::merge_map(&s.doc, &frame).unwrap();
    assert!(
        map.edges
            .iter()
            .filter(|e| px(e.seg.from) == (50.0, -20.0) || px(e.seg.to) == (50.0, -20.0))
            .count()
            >= 2,
        "{map:?}"
    );
    // Option-drag of a selected instance: a copy moves, the original stays.
    let (mut s, frame, _) = fresh();
    s.selection.clear();
    s.select_all();
    s.convert_to_symbol(
        "Box",
        ide_command::symbol::Kind::MovieClip,
        ide_command::symbol::Registration { col: 0, row: 0 },
        1,
    )
    .unwrap();
    let steps = s.history.done().len();
    s.copy_selection_by(30.0, 0.0).unwrap();
    assert_eq!(s.history.done().len(), steps + 1);
    let xs: Vec<f64> = ide_command::frame_elements(&s.doc, &frame)
        .unwrap()
        .iter()
        .filter(|e| matches!(e, PageElement::SymbolInstance(_)))
        .map(|e| ide_command::transform::panel_matrix(e)[4])
        .collect();
    assert_eq!(xs.len(), 2, "{xs:?}");
    assert!(xs.contains(&30.0), "{xs:?}");
}

/// Convert to Bitmap of a clicked fill (a part of the raw shape): the fill alone becomes
/// a bitmap, the stroke stays a shape; one History step; Undo restores the shape.
#[test]
fn convert_to_bitmap_of_a_part() {
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    let m = ide_geom::ops::rect(0, 0, 2000, 1000, 1, 1);
    s.draw_shape("Rectangle", &m).unwrap();
    let frame = s.draw_frame().unwrap();
    let before = s.fla_bytes();
    let map = ide_command::merge_map(&s.doc, &frame).unwrap();
    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
    let part = ide_geom::select::pick(&map, (50.0 * k, 25.0 * k), 1.0 * k).unwrap();
    assert!(part.strokes.is_empty());
    s.parts = vec![(frame.clone(), part)];
    s.selection.clear();
    s.convert_to_bitmap(1_800_000_000).unwrap();
    assert_eq!(s.history.done().last().unwrap().label, "Convert to Bitmap");
    let els: Vec<PageElement> = ide_command::frame_elements(&s.doc, &frame)
        .unwrap()
        .iter()
        .cloned()
        .collect();
    assert_eq!(els.len(), 2, "{els:?}");
    assert!(matches!(els[0], PageElement::BitmapInstance(_)));
    assert!(matches!(els[1], PageElement::Shape(_)));
    assert_eq!(s.selection.len(), 1);
    assert_eq!(s.selection[0].element, 0);
    // The fill's 100 × 50 bounds, no stroke on them: 100 × 50 pixels at (0, 0).
    let item = s
        .doc
        .dom
        .media
        .as_ref()
        .unwrap()
        .iter()
        .next()
        .unwrap()
        .clone();
    assert_eq!(item.name.as_deref(), Some("Bitmap 1"));
    assert_eq!(
        (item.frame_right, item.frame_bottom),
        (Some(2000.0), Some(1000.0))
    );
    s.undo();
    assert_eq!(s.fla_bytes(), before);
}

/// Convert Lines to Fills on a selected stroke part, and on a selected drawing object.
#[test]
fn convert_lines_to_fills_on_a_part_and_an_object() {
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    let m = ide_geom::ops::rect(0, 0, 2000, 2000, 1, 1);
    s.draw_shape("Rectangle", &m).unwrap();
    let frame = s.draw_frame().unwrap();
    // A click on the right side's stroke (legacy 5.5 scenario c_part).
    let map = ide_command::merge_map(&s.doc, &frame).unwrap();
    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
    let part = ide_geom::select::pick(&map, (100.0 * k, 50.0 * k), 4.0 * k).unwrap();
    assert!(!part.strokes.is_empty());
    s.parts = vec![(frame.clone(), part)];
    s.convert_lines_to_fills().unwrap();
    let map = ide_command::merge_map(&s.doc, &frame).unwrap();
    assert_eq!(
        map.edges.iter().filter(|e| e.stroke != 0).count(),
        3,
        "three sides keep their strokes"
    );
    let f = map.faces();
    assert_ne!(ide_geom::ops::fill_at(&map, &f, (100.0 * k, 50.0 * k)), 0);
    s.undo().unwrap();
    // A drawing object, selected.
    s.object_drawing = true;
    s.draw_shape("Rectangle", &ide_geom::ops::rect(4000, 0, 6000, 2000, 1, 1))
        .unwrap();
    let tl = s.timeline().unwrap();
    let n = tl
        .layers
        .as_ref()
        .unwrap()
        .iter()
        .next()
        .unwrap()
        .frames
        .as_ref()
        .unwrap()
        .iter()
        .next()
        .unwrap()
        .elements
        .as_ref()
        .unwrap()
        .items
        .len();
    s.selection = vec![ElementRef {
        layer: 0,
        keyframe: 0,
        element: n - 1,
    }];
    s.convert_lines_to_fills().unwrap();
    let e = ide_command::element(
        &s.doc,
        &s.path(ElementRef {
            layer: 0,
            keyframe: 0,
            element: n - 1,
        }),
    )
    .unwrap();
    let ide_model::PageElement::Shape(sh) = e else {
        panic!("not a shape")
    };
    assert_eq!(sh.is_drawing_object, Some(true));
    assert!(sh.strokes.as_ref().is_none_or(|l| l.iter().count() == 0));
}

/// Object Drawing mode makes a drawing object instead of merging.
#[test]
fn object_drawing_makes_drawing_objects() {
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.object_drawing = true;
    let m = ide_geom::ops::rect(0, 0, 2000, 2000, 1, 1);
    s.draw_shape("Rectangle", &m).unwrap();
    s.draw_shape("Rectangle", &m).unwrap();
    let frame = s.draw_frame().unwrap();
    assert!(ide_command::merge_map(&s.doc, &frame).is_none());
    let tl = s.timeline().unwrap();
    let layer = tl.layers.as_ref().unwrap().iter().next().unwrap();
    let f = layer.frames.as_ref().unwrap().iter().next().unwrap();
    let n = f.elements.as_ref().map_or(0, |l| l.items.len());
    assert_eq!(n, 2);
}

/// Break Apart and Ungroup of several things at once, some of which merge into the raw shape
/// and push the others up: the same from the menu and from a script.
#[test]
fn several_taken_apart_the_same_everywhere() {
    let make = || {
        let mut s = Session::new("t".into(), Document::new_blank("t"), None);
        s.run_jsfl(
            "var d = fl.getDocumentDOM();\n\
             fl.objectDrawingMode = true;\n\
             for (var i = 0; i < 4; i++)\n\
               d.addNewRectangle({left: 60 * i, top: 10, right: 60 * i + 40, bottom: 50}, 0);\n\
             fl.objectDrawingMode = false;\n\
             var f = d.getTimeline().layers[0].frames[0];\n\
             d.selection = [f.elements[1], f.elements[2]]; d.group();\n\
             d.selection = [d.getTimeline().layers[0].frames[0].elements[0]]; d.group();",
        )
        .unwrap();
        s
    };
    let count = |s: &Session| s.stage_elements().len();
    for (ungroup, call, label) in [
        (false, "breakApart", "Break Apart"),
        (true, "unGroup", "Ungroup"),
    ] {
        let mut a = make();
        let before = a.doc.clone();
        assert_eq!(count(&a), 3);
        a.select_all();
        a.take_apart_selection(ungroup).unwrap();
        // The pieces stay selected.
        assert!(!a.selection.is_empty() || !a.parts.is_empty(), "{call}");
        let mut b = make();
        b.run_jsfl(&format!(
            "var d = fl.getDocumentDOM(); d.selectAll(); d.{call}();"
        ))
        .unwrap();
        let layers = |d: &Document| d.scenes().next().unwrap().layers.clone();
        assert!(layers(&a.doc) == layers(&b.doc), "{call}");
        assert!(layers(&a.doc) != layers(&before), "{call}");
        for s in [&mut a, &mut b] {
            assert_eq!(s.history.done().last().unwrap().label, label);
        }
        // Every one was taken apart: no group is left.
        let left = format!("{:?}", layers(&a.doc));
        assert!(!left.contains("Group("), "{call}");
        a.undo();
        assert!(layers(&a.doc) == layers(&before), "{call}");
    }
}

/// A script's Distribute to Layers of a picked part of a raw shape is undone whole: the part
/// is back in its shape.
#[test]
fn scripted_distribute_is_undone_whole() {
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.run_jsfl(
        "var d = fl.getDocumentDOM(); fl.objectDrawingMode = false;\n\
         d.addNewRectangle({left: 10, top: 10, right: 50, bottom: 50}, 0);\n\
         d.addNewOval({left: 100, top: 10, right: 150, bottom: 50});",
    )
    .unwrap();
    let layers = |s: &Session| s.doc.scenes().next().unwrap().layers.clone();
    let before = layers(&s);
    s.run_jsfl(
        "var d = fl.getDocumentDOM(); d.selectNone();\n\
         d.mouseClick({x: 30, y: 30}, false, true); d.distributeToLayers();",
    )
    .unwrap();
    let after = layers(&s);
    assert!(after != before);
    s.undo();
    assert!(layers(&s) == before, "{:?}\n{before:?}", layers(&s));
    s.redo();
    assert!(layers(&s) == after);
}

/// Duplicate and Unlock All inside a group act on its members.
#[test]
fn duplicate_and_unlock_in_a_group() {
    let (mut s, f) = two_raw();
    s.group_selection().unwrap();
    let er = s.selection[0];
    assert!(s.enter_group(er));
    s.text_new((40.0, 150.0), None).unwrap();
    s.text_type("abc");
    s.text_end();
    let inside = ide_command::FramePath {
        group: vec![er.element],
        ..f.clone()
    };
    let members = |s: &Session| {
        (ide_command::list_ref(&s.doc, &inside).unwrap().unwrap())
            .items
            .len()
    };
    let n = members(&s);
    let text = ElementRef {
        element: n - 1,
        ..er
    };
    let picked = |s: &Session| s.selection.iter().map(|e| e.element).collect::<Vec<_>>();
    s.selection = vec![text];
    s.duplicate().unwrap();
    assert_eq!((members(&s), picked(&s)), (n + 1, vec![n]));
    s.duplicate_and_transform(&[]).unwrap();
    assert_eq!((members(&s), picked(&s)), (n + 2, vec![n + 1]));
    assert_eq!(ide_command::frame_elements(&s.doc, &f).unwrap().len(), 1);
    s.lock_selection().unwrap();
    assert!(picked(&s).is_empty());
    s.unlock_all().unwrap();
    assert_eq!(picked(&s), [n + 1]);
    assert!(s.unlock_all().is_err());
}

/// A new keyframe or layer with a drawing object open: it closes first, and the new keyframe
/// has a drawing object too.
#[test]
fn timeline_edits_close_a_drawing_object() {
    let start = || {
        let mut s = session();
        s.object_drawing = true;
        s.draw_shape("Rectangle", &ide_geom::ops::rect(0, 0, 2000, 2000, 1, 0))
            .unwrap();
        let tl = s.current().timeline.clone();
        let er = (s.renderer.selectable(&tl, 0).into_iter())
            .find(|&er| {
                matches!(ide_command::element(&s.doc, &s.path(er)),
                    Some(PageElement::Shape(x)) if x.is_drawing_object == Some(true))
            })
            .unwrap();
        s.open_drawing(er).unwrap();
        (s, tl)
    };
    let groups = |s: &Session, tl: &TimelineRef| {
        let t = s.doc.timeline(tl).unwrap();
        let frames = t.layers.iter().flat_map(|l| l.iter()).flat_map(|l| {
            let f = l.frames.iter().flat_map(|f| f.iter());
            f.flat_map(|f| f.elements.iter().flat_map(|e| e.iter()))
        });
        let all: Vec<_> = frames.collect();
        let open = all.iter().filter(|e| matches!(e, PageElement::Group(_)));
        let closed = (all.iter())
            .filter(|e| matches!(e, PageElement::Shape(x) if x.is_drawing_object == Some(true)));
        (open.count(), closed.count())
    };
    let (mut s, tl) = start();
    let n = groups(&s, &tl).1;
    assert_eq!(groups(&s, &tl).0, 1);
    let layer = s.selected_layer.unwrap();
    s.select_frames((layer, layer), (0, 1));
    s.frame_action(FrameAction::InsertKeyframe).unwrap();
    let (open, closed) = groups(&s, &tl);
    assert!(open == 0 && closed >= n + 2, "{open} {closed}");
    let (mut s, tl) = start();
    s.layer_action(LayerAction::New(ide_command::layers::Kind::Normal))
        .unwrap();
    assert_eq!(groups(&s, &tl), (0, n + 1));
    assert!(s.current().group.is_none());
}

/// Deleting in the Library: a folder with things in it selected too, and the symbol being
/// edited. A paste brings back what was deleted since the copy.
#[test]
fn library_deletes() {
    let mut s = session();
    s.new_symbol("S", Default::default()).unwrap();
    s.exit_to(0);
    s.library_action(LibraryAction::NewFolder).unwrap();
    let folder = s.selected_item.clone().unwrap();
    s.library_action(LibraryAction::MoveToFolder(
        folder.clone(),
        vec!["S".into()],
        false,
    ))
    .unwrap();
    let inside = format!("{folder}/S");
    s.edit_symbol(&inside);
    assert_eq!(s.path.len(), 2);
    let before = s.doc.clone();
    s.library_action(LibraryAction::DeleteAll(vec![
        folder.clone(),
        inside.clone(),
    ]))
    .unwrap();
    assert_eq!(s.path.len(), 1);
    assert!(!ide_command::library::is_folder(&s.doc, &folder));
    assert!(ide_command::library::symbol_item(&s.doc, &inside).is_none());

    let item = ide_model::PageElement::SymbolInstance(ide_model::element::SymbolInstance {
        library_item_name: Some(inside.clone()),
        ..Default::default()
    });
    assert_eq!(s.gone(vec![inside.clone()]), std::slice::from_ref(&inside));
    s.paste_from(&[item], Some(&before), None, Default::default())
        .unwrap();
    assert!(ide_command::library::symbol_item(&s.doc, &inside).is_some());
}
