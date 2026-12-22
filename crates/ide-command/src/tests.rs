//! Tests of `lib.rs`.

use super::*;

/// A gradient stroke drawn with a tool is fitted as legacy 5.5 fits it; drawn by a script it has no
/// matrix.
#[test]
fn gradient_strokes_fitted_when_drawn_by_hand() {
    use ide_geom::xfl::{GradientPaint, Paint, Pattern, Pen};
    let frame = FramePath {
        timeline: TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        group: Vec::new(),
    };
    let pen = Pen {
        paint: Paint {
            pattern: Some(Pattern::Gradient(GradientPaint {
                stops: vec![(0.0, "#000000".into(), 1.0), (1.0, "#FFFFFF".into(), 1.0)],
                ..Default::default()
            })),
            ..Paint::solid("#000000")
        },
        weight: 1.0,
        caps: None,
        joints: None,
        style: None,
        more: Default::default(),
    };
    // Legacy 5.5's rectangle: 66 to 265.95 px across, 139 to 259 down.
    let r = ide_geom::ops::rect(1320, 2780, 5319, 5180, 0, 1);
    let matrix = |c: Command| {
        let mut d = Document::new_blank("t");
        crate::apply(&mut d, &c).unwrap();
        let shape = merge_shape_of(&d, &frame).unwrap();
        let st = shape.strokes.unwrap().items[0].clone();
        let ide_model::Item::Typed(st) = st else {
            panic!()
        };
        match st.stroke.unwrap().fill.unwrap().get().cloned() {
            Some(ide_model::style::Fill::Gradient(g)) => g.matrix.map(|m| {
                let m = m.get().cloned().unwrap();
                (m.a, m.d, m.tx, m.ty)
            }),
            f => panic!("{f:?}"),
        }
    };
    let d = Document::new_blank("t");
    assert_eq!(
        matrix(draw_on_frame(&d, &frame, &r, None, Some(&pen)).unwrap()),
        Some((
            Some(0.122650146484375),
            Some(0.0738525390625),
            Some(165.95),
            Some(199.0)
        ))
    );
    assert_eq!(
        matrix(draw_scripted(&d, &frame, &r, None, Some(&pen), false).unwrap()),
        None
    );
}

/// An imported file's clip (an SVG group with a blend mode or filter): a movie clip of
/// its own, whose instance in the imported graphic has the blend mode and filter.
#[test]
fn import_vector_makes_clips() {
    let mut doc = Document::new_blank("t");
    let shape = PageElement::Shape(ide_model::Shape {
        is_drawing_object: Some(true),
        ..Default::default()
    });
    let place = PageElement::SymbolInstance(ide_model::element::SymbolInstance {
        library_item_name: Some("#clip 1".into()),
        ..Default::default()
    });
    let clip = VectorClip {
        id: "#clip 1".into(),
        elements: vec![shape],
        blend: Some("multiply".into()),
        alpha: Some(0.5),
        filters: vec![(
            "BlurFilter".into(),
            vec![
                ("blurX".into(), filters::Value::Num(8.06)),
                ("blurY".into(), filters::Value::Num(8.06)),
                ("quality".into(), filters::Value::Str("high".into())),
            ],
        )],
    };
    let (c, name, notes) =
        import_vector(&doc, "/x/art.svg", vec![place], &[], vec![clip], 5, None).unwrap();
    assert!(notes.is_empty());
    apply(&mut doc, &c).unwrap();
    assert_eq!(name, "art");
    let sym = |n: &str| {
        doc.symbols
            .values()
            .find(|f| f.item.name.as_deref() == Some(n))
            .unwrap_or_else(|| panic!("no symbol {n}"))
    };
    // The clip: a movie clip (no symbolType).
    assert_eq!(sym("art clip 1").item.symbol_type, None);
    let tl = sym("art")
        .item
        .timeline
        .as_ref()
        .unwrap()
        .iter()
        .next()
        .unwrap();
    let layer = tl.layers.as_ref().unwrap().iter().next().unwrap();
    let frame = layer.frames.as_ref().unwrap().iter().next().unwrap();
    let Some(ide_model::Item::Typed(PageElement::SymbolInstance(i))) =
        frame.elements.as_ref().unwrap().items.first()
    else {
        panic!("no instance")
    };
    assert_eq!(i.library_item_name.as_deref(), Some("art clip 1"));
    assert_eq!(i.blend_mode.as_deref(), Some("multiply"));
    let c = i.color.as_ref().and_then(|w| w.get()).unwrap();
    assert_eq!(c.alpha_multiplier, Some(0.5));
    let f = i.filters.as_ref().unwrap().iter().next().unwrap();
    assert_eq!(
        (f.kind.as_str(), f.blur_x, f.quality),
        ("BlurFilter", Some(8.06), Some(3))
    );
}

const DOM: &str = r##"<DOMDocument xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns="http://ns.adobe.com/xfl/2008/" width="320" height="240">
  <timelines>
    <DOMTimeline name="Scene 1">
      <layers>
        <DOMLayer name="Layer 1" color="#4FFF4F">
          <frames>
            <DOMFrame index="0" keyMode="9728">
              <elements>
                <DOMSymbolInstance libraryItemName="a">
                  <matrix>
                    <Matrix tx="10" ty="20"/>
                  </matrix>
                </DOMSymbolInstance>
                <DOMShape>
                  <fills>
                    <FillStyle index="1">
                      <SolidColor/>
                    </FillStyle>
                  </fills>
                  <edges>
                    <Edge fillStyle1="1" edges="!0 0|200 0!200 0|200 200"/>
                  </edges>
                </DOMShape>
                <DOMGroup>
                  <members>
                    <DOMSymbolInstance libraryItemName="a"/>
                  </members>
                </DOMGroup>
              </elements>
            </DOMFrame>
          </frames>
        </DOMLayer>
      </layers>
    </DOMTimeline>
  </timelines>
</DOMDocument>
"##;

fn doc() -> Document {
    let x =
        ide_xfl::XflFiles::from_files([("DOMDocument.xml".to_owned(), DOM.as_bytes().to_vec())]);
    Document::load(&x).unwrap()
}

fn path(i: Vec<usize>) -> ElementPath {
    ElementPath {
        timeline: TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        element: i,
    }
}

fn dom_bytes(d: &Document) -> Vec<u8> {
    d.save().get("DOMDocument.xml").unwrap().to_vec()
}

#[test]
fn merged_steps_undo_together() {
    let mut d = doc();
    let original = dom_bytes(&d);
    let mut h = History::default();
    let mv = |dx| Command::Translate {
        path: path(vec![0]),
        dx,
        dy: 0.0,
    };
    h.run(&mut d, "Keep", mv(1.0)).unwrap();
    let kept = dom_bytes(&d);
    h.run(&mut d, "A", mv(2.0)).unwrap();
    h.run(&mut d, "B", mv(3.0)).unwrap();
    let both = dom_bytes(&d);
    h.merge_last(2, "Drop");
    assert_eq!(h.done().len(), 2);
    assert_eq!(h.done()[1].label, "Drop");
    assert_eq!(h.undo(&mut d).as_deref(), Some("Drop"));
    assert_eq!(dom_bytes(&d), kept);
    h.redo(&mut d).unwrap();
    assert_eq!(dom_bytes(&d), both);
    h.undo(&mut d);
    h.undo(&mut d);
    assert_eq!(dom_bytes(&d), original);
    // Nothing to merge: unchanged.
    h.merge_last(5, "x");
    h.merge_last(1, "x");
    assert_eq!(h.undone().len(), 2);
}

#[test]
fn translate_and_undo_restore_the_file() {
    let mut d = doc();
    let original = dom_bytes(&d);
    let mut h = History::default();
    h.run(
        &mut d,
        "Move",
        Command::Translate {
            path: path(vec![0]),
            dx: 5.03,
            dy: -1.0,
        },
    )
    .unwrap();
    let PageElement::SymbolInstance(i) = element(&d, &path(vec![0])).unwrap() else {
        panic!()
    };
    let m = i.matrix.as_ref().unwrap().get().unwrap();
    // Snapped to twips.
    assert_eq!((m.tx, m.ty), (Some(15.05), Some(19.0)));
    h.undo(&mut d).unwrap();
    assert_eq!(dom_bytes(&d), original);
    h.redo(&mut d).unwrap();
    assert_ne!(dom_bytes(&d), original);
}

#[test]
fn shapes_and_groups_move_their_content() {
    let mut d = doc();
    apply(
        &mut d,
        &Command::Translate {
            path: path(vec![1]),
            dx: 1.0,
            dy: 2.0,
        },
    )
    .unwrap();
    let PageElement::Shape(s) = element(&d, &path(vec![1])).unwrap() else {
        panic!()
    };
    let e = s.edges.as_ref().unwrap().iter().next().unwrap();
    assert_eq!(e.edges.as_deref(), Some("!20 40|220 40!220 40|220 240"));
    apply(
        &mut d,
        &Command::Translate {
            path: path(vec![2]),
            dx: 3.0,
            dy: 0.0,
        },
    )
    .unwrap();
    let PageElement::SymbolInstance(i) = element(&d, &path(vec![2, 0])).unwrap() else {
        panic!()
    };
    assert_eq!(i.matrix.as_ref().unwrap().get().unwrap().tx, Some(3.0));
}

#[test]
fn document_settings_round_trip() {
    let mut d = doc();
    let original = dom_bytes(&d);
    let inv = apply(
        &mut d,
        &Command::SetDocument(DocumentSettings {
            width: 640.0,
            height: 480.0,
            frame_rate: 12.0,
            background_color: "#336699".into(),
            ruler_units: 3,
            auto_save: true,
            auto_save_minutes: 5,
        }),
    )
    .unwrap();
    assert_eq!(d.dom.width(), 640.0);
    assert_eq!(d.dom.background_color(), "#336699");
    assert_eq!(d.dom.ruler_unit_type.as_deref(), Some("centimeters"));
    assert_eq!(d.dom.auto_save_enabled, Some(true));
    assert_eq!(d.dom.auto_save_interval_minutes, Some(5));
    apply(&mut d, &inv).unwrap();
    assert_eq!(dom_bytes(&d), original);
}

#[test]
fn legacy_writes_fifteen_digits() {
    assert_eq!(fixed(46341.0 / 65536.0).to_string(), "0.707107543945312");
    assert_eq!(fixed(0.5), 0.5);
}

/// As legacy 5.5 does it: a frame's raw shape has its edges moved, a group and its raw-shape member
/// each get the transform as a matrix, instances compose it.
#[test]
fn transform_as_legacy_does_and_undo_restores() {
    let mut d = doc();
    let original = dom_bytes(&d);
    let mut h = History::default();
    let half = [0.5, 0.0, 0.0, 0.5, 0.0, 0.0];
    for i in 0..3 {
        h.run(
            &mut d,
            "Scale",
            Command::Transform {
                path: path(vec![i]),
                by: half,
            },
        )
        .unwrap();
    }
    let PageElement::SymbolInstance(i) = element(&d, &path(vec![0])).unwrap() else {
        panic!()
    };
    let m = i.matrix.as_ref().unwrap().get().unwrap();
    assert_eq!(
        (m.a, m.d, m.tx, m.ty),
        (Some(0.5), Some(0.5), Some(5.0), Some(10.0))
    );
    let PageElement::Shape(sh) = element(&d, &path(vec![1])).unwrap() else {
        panic!()
    };
    assert!(sh.matrix.is_none());
    let e = sh.edges.as_ref().unwrap().iter().next().unwrap();
    assert_eq!(e.edges.as_deref(), Some("!0 0|100 0!100 0|100 100"));
    let PageElement::Group(g) = element(&d, &path(vec![2])).unwrap() else {
        panic!()
    };
    assert_eq!(get_matrix(&g.matrix), half);
    assert_eq!(
        element_matrix(element(&d, &path(vec![2, 0])).unwrap()),
        Some(half)
    );
    for _ in 0..3 {
        h.undo(&mut d).unwrap();
    }
    assert_eq!(dom_bytes(&d), original);
}

/// Gradient fills fitted as legacy 5.5's tools fit them. Exactly, but that a linear gradient in an
/// oval is a twip narrower there.
#[test]
fn gradients_fit_like_legacy() {
    use ide_geom::xfl::{GradientPaint, Paint};
    let mut d = Document::new_blank("t");
    let frame = FramePath {
        timeline: TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        group: Vec::new(),
    };
    let grad = |radial: bool| Paint {
        pattern: Some(ide_geom::xfl::Pattern::Gradient(GradientPaint::two(
            radial, "#FF0000", "#0000FF",
        ))),
        ..Paint::solid("#FF0000")
    };
    let mut h = History::default();
    let mut draw = |d: &mut Document, m: ide_geom::Map, p: &Paint| {
        let c = draw_on_frame(d, &frame, &m, Some(p), None).unwrap();
        h.run(d, "Draw", c).unwrap();
    };
    let rect = ide_geom::ops::rect;
    let oval = ide_geom::ops::oval;
    draw(
        &mut d,
        rect(6000, 800, 8000, 2800, 1, 0),
        &Paint::solid("#00FF00"),
    );
    draw(&mut d, rect(500, 2980, 2500, 4180, 1, 0), &grad(false));
    draw(&mut d, oval(3300, 2980, 5300, 4580, 1, 0), &grad(false));
    draw(&mut d, rect(500, 4680, 2500, 5680, 1, 0), &grad(true));
    draw(&mut d, oval(3300, 4780, 5300, 5680, 1, 0), &grad(true));
    let c = paint_frame(&d, &frame, (350.0, 90.0), &grad(false))
        .unwrap()
        .unwrap();
    h.run(&mut d, "Paint Bucket", c).unwrap();
    // The fitted matrices, by where their fills are.
    let (_, _, shape, map) = merge_state(&d, &frame).unwrap();
    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
    let faces = map.faces();
    let matrix_at = |x: f64, y: f64| {
        let f = ide_geom::ops::fill_at(&map, &faces, (x * k, y * k));
        let fs = shape
            .fills
            .as_ref()
            .unwrap()
            .iter()
            .find(|s| s.index == Some(f))
            .unwrap();
        let Some(ide_model::style::Fill::Gradient(g)) = &fs.fill else {
            panic!("no gradient at ({x}, {y})")
        };
        g.matrix.as_ref().and_then(|w| w.get()).unwrap().values()
    };
    assert_eq!(
        matrix_at(75.0, 179.0),
        [0.06103515625, 0.0, 0.0, 0.03662109375, 75.0, 179.0]
    );
    assert_eq!(
        matrix_at(75.0, 259.0),
        [0.0682373046875, 0.0, 0.0, 0.0682373046875, 75.0, 259.0]
    );
    assert_eq!(
        matrix_at(350.0, 90.0),
        [0.06103515625, 0.0, 0.0, 0.06103515625, 350.0, 90.0]
    );
    let near = |a: [f64; 6], b: [f64; 6], scale: f64, at: f64| {
        (0..4).all(|i| (a[i] - b[i]).abs() <= scale) && (4..6).all(|i| (a[i] - b[i]).abs() <= at)
    };
    let lo = matrix_at(215.0, 189.0);
    assert!(
        near(
            lo,
            [0.061004638671875, 0.0, 0.0, 0.048828125, 214.95, 189.0],
            4e-5,
            0.06
        ),
        "{lo:?}"
    );
    let ro = matrix_at(215.0, 261.5);
    assert_eq!(
        ro,
        [0.0618896484375, 0.0, 0.0, 0.0618896484375, 215.0, 261.5]
    );
    // Written as legacy 5.5 writes them.
    let xml = String::from_utf8(dom_bytes(&d)).unwrap();
    assert!(
        xml.contains("<Matrix a=\"0.06103515625\" d=\"0.03662109375\" tx=\"75\" ty=\"179\"/>"),
        "{xml}"
    );
    assert!(
        xml.contains("<GradientEntry color=\"#FF0000\" ratio=\"0\"/>"),
        "{xml}"
    );
    assert!(
        xml.contains("<GradientEntry color=\"#0000FF\" ratio=\"1\"/>"),
        "{xml}"
    );
}

/// Bitmap fills placed as legacy 5.5's tools place them: at its own size, centred on each area,
/// clipped.
#[test]
fn bitmap_fills_centre_like_legacy() {
    use ide_geom::xfl::{Paint, Pattern};
    let mut d = Document::new_blank("t");
    d.dom
        .media
        .get_or_insert_with(|| ide_model::List::new("media"))
        .push(ide_model::LibItem {
            kind: "DOMBitmapItem".into(),
            name: Some("tile.png".into()),
            frame_right: Some(800.0),
            frame_bottom: Some(600.0),
            ..Default::default()
        });
    let frame = FramePath {
        timeline: TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        group: Vec::new(),
    };
    assert_eq!(bitmap_names(&d), vec!["tile.png".to_owned()]);
    let tile = Paint {
        pattern: Some(Pattern::Bitmap(bitmap_paint(&d, "tile.png").unwrap())),
        ..Paint::solid("#000000")
    };
    let mut h = History::default();
    for (m, p) in [
        (
            ide_geom::ops::rect(6000, 800, 8000, 2800, 1, 0),
            Paint::solid("#00FF00"),
        ),
        (
            ide_geom::ops::rect(500, 2980, 2500, 4180, 1, 0),
            tile.clone(),
        ),
        (
            ide_geom::ops::oval(3300, 2980, 5300, 4580, 1, 0),
            tile.clone(),
        ),
    ] {
        let c = draw_on_frame(&d, &frame, &m, Some(&p), None).unwrap();
        h.run(&mut d, "Draw", c).unwrap();
    }
    let c = paint_frame(&d, &frame, (350.0, 90.0), &tile)
        .unwrap()
        .unwrap();
    h.run(&mut d, "Paint Bucket", c).unwrap();
    let xml = String::from_utf8(dom_bytes(&d)).unwrap();
    for m in [
        r#"<Matrix a="20" d="20" tx="55" ty="164"/>"#,
        r#"<Matrix a="20" d="20" tx="195" ty="174"/>"#,
        r#"<Matrix a="20" d="20" tx="330" ty="75"/>"#,
    ] {
        assert!(xml.contains(m), "{m} in {xml}");
    }
    assert_eq!(
        xml.matches(r#"<BitmapFill bitmapPath="tile.png" bitmapIsClipped="true">"#)
            .count(),
        3,
        "{xml}"
    );
}

/// File ▸ Import: a PNG becomes a lossless library bitmap and an instance on the stage;
/// saving keeps both; undo removes both exactly.
#[test]
fn import_a_png() {
    let mut d = Document::new_blank("t");
    let original = dom_bytes(&d);
    let mut png_bytes = Vec::new();
    {
        let mut e = png::Encoder::new(&mut png_bytes, 3, 2);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        let mut w = e.write_header().unwrap();
        let px: Vec<u8> = (0..6)
            .flat_map(|i| [i * 40, 0, 255 - i * 40, 255])
            .collect();
        w.write_image_data(&px).unwrap();
    }
    let frame = FramePath {
        timeline: TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        group: Vec::new(),
    };
    let (c, name) =
        import_bitmap(&d, "/tmp/pic.png", &png_bytes, 1_700_000_000, Some(&frame)).unwrap();
    assert_eq!(name, "pic.png");
    let mut h = History::default();
    h.run(&mut d, "Import", c).unwrap();
    let xml = String::from_utf8(dom_bytes(&d)).unwrap();
    // Attributes as legacy 5.5 orders them.
    assert!(
            xml.contains(
                r#"<DOMBitmapItem name="pic.png" itemID="6553f100-00000001" sourceExternalFilepath="/tmp/pic.png" sourceLastImported="1700000000" externalFileCRC32="6380279" externalFileSize="94" useImportedJPEGData="false" compressionType="lossless" originalCompressionType="lossless" quality="50" href="pic.png" bitmapDataHRef="M 1 1700000000.dat" frameRight="60" frameBottom="40"/>"#
            ),
            "{xml}"
        );
    assert!(
        xml.contains(r#"<DOMBitmapInstance libraryItemName="pic.png""#),
        "{xml}"
    );
    let dat = d.other.get("bin/M 1 1700000000.dat").unwrap();
    assert_eq!(ide_xfl::bitmap::size(dat), Some((3, 2)));
    assert_eq!(bitmap_names(&d), vec!["pic.png".to_owned()]);
    // Again: a second name.
    let (c, name2) = import_bitmap(&d, "pic.png", &png_bytes, 1_700_000_001, None).unwrap();
    assert_eq!(name2, "pic 2.png");
    h.run(&mut d, "Import", c).unwrap();
    assert!(d.other.get("bin/M 2 1700000001.dat").is_some());
    // A JPEG keeps its stream and gets legacy 5.5's frame trailer (all 107 corpus JPEGs have one;
    // without it legacy 5.5 misreads the size).
    let jpeg: Vec<u8> = [
        &[
            0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x00, 0x1E, 0x00, 0x28,
        ][..],
        &[
            0x03, 0x01, 0x22, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01, 0xFF, 0xD9,
        ],
    ]
    .concat();
    let (c, jname) = import_bitmap(&d, "photo.jpg", &jpeg, 1_700_000_002, None).unwrap();
    h.run(&mut d, "Import", c).unwrap();
    let dat = d.other.get("bin/M 3 1700000002.dat").unwrap();
    assert_eq!(&dat[..jpeg.len()], &jpeg[..]);
    let trailer: Vec<u32> = dat[jpeg.len()..]
        .chunks(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    assert_eq!(trailer, vec![0, 800, 0, 600]);
    let xml = String::from_utf8(dom_bytes(&d)).unwrap();
    assert!(
        xml.contains(&format!(r#"name="{jname}""#)) && xml.contains(r#"isJPEG="true""#),
        "{xml}"
    );
    h.undo(&mut d).unwrap();
    // Not an image.
    assert_eq!(
        import_bitmap(&d, "x.txt", b"hello", 0, None).err(),
        Some(ImportError::Format)
    );
    h.undo(&mut d).unwrap();
    h.undo(&mut d).unwrap();
    assert_eq!(dom_bytes(&d), original);
    assert!(d.other.get("bin/M 1 1700000000.dat").is_none());
}

/// Group, Ungroup and Break Apart, as legacy 5.5 does them.
#[test]
fn combine_objects_like_legacy() {
    use ide_geom::xfl::{Paint, Pen};
    let frame = FramePath {
        timeline: TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        group: Vec::new(),
    };
    let run = |d: &mut Document, c: Command| {
        History::default().run(d, "x", c).unwrap();
    };
    // An edge set as (segment, left colour, right colour, stroked), order and direction
    // ignored.
    type Sig = Vec<((i64, i64, i64, i64, i64, i64), String, String, bool)>;
    fn sig(shape: &ide_model::Shape) -> Sig {
        let colour = |i: u32| -> String {
            if i == 0 {
                return "-".into();
            }
            shape
                .fills
                .as_ref()
                .and_then(|l| l.iter().find(|f| f.index == Some(i)))
                .and_then(|f| match &f.fill {
                    Some(ide_model::style::Fill::Solid(c)) => {
                        Some(c.color.clone().unwrap_or_else(|| "#000000".into()))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| "?".into())
        };
        let map = ide_geom::xfl::from_shape(shape);
        let mut v: Sig = ide_geom::ops::canonical(&map)
            .into_iter()
            .map(|(s, f0, f1, st)| {
                let c = s.ctrl.unwrap_or(ide_geom::seg::Pt {
                    x: (s.from.x + s.to.x) / 2,
                    y: (s.from.y + s.to.y) / 2,
                });
                let k = ide_geom::seg::PER_TWIP;
                (
                    (
                        s.from.x / k,
                        s.from.y / k,
                        c.x / k,
                        c.y / k,
                        s.to.x / k,
                        s.to.y / k,
                    ),
                    colour(f0),
                    colour(f1),
                    st != 0,
                )
            })
            .collect();
        v.sort();
        v
    }
    // Legacy 5.5's result shape: fill colours by index, edges as saved.
    fn legacy(fills: &[&str], stroked: bool, edges: &[(u32, u32, u32, &str)]) -> Sig {
        let mut s = ide_model::Shape::default();
        let mut fl = ide_model::List::new("fills");
        for (i, c) in fills.iter().enumerate() {
            fl.push(ide_model::style::FillStyle {
                index: Some(i as u32 + 1),
                fill: Some(ide_model::style::Fill::Solid(
                    ide_model::style::SolidColor {
                        color: Some(c.to_string()),
                        ..Default::default()
                    },
                )),
                ..Default::default()
            });
        }
        s.fills = Some(fl);
        let _ = stroked;
        let mut el = ide_model::List::new("edges");
        for &(f0, f1, st, e) in edges {
            el.push(ide_model::Edge {
                fill_style0: (f0 != 0).then_some(f0),
                fill_style1: (f1 != 0).then_some(f1),
                stroke_style: (st != 0).then_some(st),
                edges: Some(e.into()),
                ..Default::default()
            });
        }
        s.edges = Some(el);
        sig(&s)
    }
    let shapes = |d: &Document| -> Vec<Sig> {
        list_ref(d, &frame)
            .flatten()
            .map(|l| {
                l.items
                    .iter()
                    .filter_map(|it| match it {
                        ide_model::Item::Typed(PageElement::Shape(s)) => Some(sig(s)),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let red = Paint::solid("#FF0000");
    let blue = Paint::solid("#0000FF");
    let green = Paint::solid("#00FF00");
    let pen = |c: &str, w: f64| Pen {
        paint: Paint::solid(c),
        weight: w,
        caps: None,
        joints: None,
        style: None,
        more: Default::default(),
    };
    let rect = ide_geom::ops::rect;
    let oval = ide_geom::ops::oval;
    // Two stroked objects: a red rectangle (black 2) under a blue oval (green 4).
    let two = |objects: bool, rect_pen: Option<Pen>, oval_pen: Option<Pen>| {
        let mut d = Document::new_blank("t");
        let r = rect(0, 0, 2000, 2000, 1, rect_pen.is_some() as u32);
        let c = if objects {
            draw_object(&d, &frame, &r, Some(&red), rect_pen.as_ref())
        } else {
            draw_on_frame(&d, &frame, &r, Some(&red), rect_pen.as_ref())
        };
        run(&mut d, c.unwrap());
        let o = oval(1000, 1000, 3000, 3000, 1, oval_pen.is_some() as u32);
        let c = draw_object(&d, &frame, &o, Some(&blue), oval_pen.as_ref()).unwrap();
        run(&mut d, c);
        d
    };
    // Three unstroked objects.
    let three = |a: (i64, i64, i64, i64, &Paint, bool),
                 b: (i64, i64, i64, i64, &Paint, bool),
                 c: (i64, i64, i64, i64, &Paint, bool)| {
        let mut d = Document::new_blank("t");
        for (l, t, r, bo, p, is_oval) in [a, b, c] {
            let m = if is_oval {
                oval(l, t, r, bo, 1, 0)
            } else {
                rect(l, t, r, bo, 1, 0)
            };
            let c = draw_object(&d, &frame, &m, Some(p), None).unwrap();
            run(&mut d, c);
        }
        d
    };
    let check = |name: &str, mut d: Document, which: &[usize], op: Combine, want: Vec<Sig>| {
        let c = combine(&d, &frame, which, op).unwrap();
        run(&mut d, c);
        let got = shapes(&d);
        // Crossings may round differently by under a twip (legacy 5.5 keeps half twips).
        let near = |a: &Sig, b: &Sig| {
            a.len() == b.len()
                && a.iter().zip(b).all(|(x, y)| {
                    let (p, q) = (x.0, y.0);
                    [
                        (p.0, q.0),
                        (p.1, q.1),
                        (p.2, q.2),
                        (p.3, q.3),
                        (p.4, q.4),
                        (p.5, q.5),
                    ]
                    .iter()
                    .all(|(u, v)| (u - v).abs() <= 1)
                        && (&x.1, &x.2, x.3) == (&y.1, &y.2, y.3)
                })
        };
        assert!(
            got.len() == want.len() && got.iter().zip(&want).all(|(a, b)| near(a, b)),
            "{name}:\n ours {got:?}\n legacy {want:?}"
        );
    };
    let black2 = || Some(pen("#000000", 2.0));
    let green4 = || Some(pen("#00FF00", 4.0));
    let rect_outline = "!1000 2000|0 2000!0 2000|0 0!0 0|2000 0!2000 0|2000 1000";
    let quarter = "!1000 2000[1000 1586 1293 1293!1293 1293[1586 1000 2000 1000";
    let quad = "!2000 2000|1000 2000!1000 2000[1000 1586 1293 1293!1293 1293[1586 1000 2000 1000!2000 1000|2000 2000";
    check(
        "cb_union",
        two(true, black2(), green4()),
        &[0, 1],
        Combine::Union,
        vec![legacy(
            &["#FF0000", "#0000FF"],
            true,
            &[
                (
                    0,
                    2,
                    2,
                    "!2000 1000[2414 1000 2707 1293!2707 1293[3000 1586 3000 2000!3000 2000[3000 2414 2707 2707!2707 2707[2414 3000 2000 3000!2000 3000[1586 3000 1293 2707!1293 2707[1000 2414 1000 2000",
                ),
                (0, 1, 1, rect_outline),
                (1, 2, 2, quarter),
            ],
        )],
    );
    check(
        "cb_union_shape",
        two(false, Some(pen("#000000", 1.0)), None),
        &[0, 1],
        Combine::Union,
        vec![legacy(
            &["#FF0000", "#0000FF"],
            true,
            &[
                (
                    0,
                    2,
                    0,
                    "!2000 1000[2414 1000 2707 1293!2707 1293[3000 1586 3000 2000!3000 2000[3000 2414 2707 2707!2707 2707[2414 3000 2000 3000!2000 3000[1586 3000 1293 2707!1293 2707[1000 2414 1000 2000",
                ),
                (0, 1, 1, rect_outline),
                (1, 2, 0, quarter),
            ],
        )],
    );
    for (name, rp, op_, stroked) in [
        ("cb_intersect", black2(), green4(), true),
        ("cb_isect_a", None, green4(), true),
        ("cb_isect_b", black2(), None, false),
    ] {
        check(
            name,
            two(true, rp, op_),
            &[0, 1],
            Combine::Intersect,
            vec![legacy(
                &["#0000FF"],
                stroked,
                &[(0, 1, stroked as u32, quad)],
            )],
        );
    }
    check(
        "cb_punch",
        two(true, black2(), green4()),
        &[0, 1],
        Combine::Punch,
        vec![legacy(
            &["#FF0000"],
            true,
            &[(0, 1, 1, rect_outline), (1, 0, 0, quarter)],
        )],
    );
    check(
        "cb_crop",
        two(true, black2(), green4()),
        &[0, 1],
        Combine::Crop,
        vec![legacy(
            &["#FF0000"],
            true,
            &[
                (0, 1, 0, quarter),
                (0, 1, 1, "!2000 1000|2000 2000!2000 2000|1000 2000"),
            ],
        )],
    );
    check(
        "cb_intersect3",
        three(
            (0, 0, 2000, 2000, &red, false),
            (1000, 1000, 3000, 3000, &blue, true),
            (1200, 0, 4000, 1600, &green, false),
        ),
        &[0, 1, 2],
        Combine::Intersect,
        vec![legacy(
            &["#00FF00"],
            false,
            &[(
                0,
                1,
                0,
                "!2000 1600|1200 1600!1200 1600|1200 1398.5!1200 1398.5[#4DA.13 #53F.ED 1293 1293!1293 1293[1586 1000 2000 1000!2000 1000|2000 1600",
            )],
        )],
    );
    let punch3 = || {
        three(
            (0, 0, 2000, 2000, &red, false),
            (2400, 0, 4400, 2000, &green, false),
            (1000, 400, 3400, 1600, &blue, true),
        )
    };
    check(
        "cb_punch3",
        punch3(),
        &[0, 1, 2],
        Combine::Punch,
        vec![
            legacy(
                &["#FF0000"],
                false,
                &[(
                    0,
                    1,
                    0,
                    "!2000 407.5[#65D.F7 #1B4.5 1351 575!1351 575[1000 751 1000 1000!1000 1000[1000 1249 1351 1424!1351 1424[#65D.F7 #61B.7B 2000 1592.5!2000 1592.5|2000 2000!2000 2000|0 2000!0 2000|0 0!0 0|2000 0!2000 0|2000 407.5",
                )],
            ),
            legacy(
                &["#00FF00"],
                false,
                &[(
                    0,
                    1,
                    0,
                    "!4400 2000|2400 2000!2400 2000|2400 1592.5!2400 1592.5[#AD1.D8 #61B.79 3048 1424!3048 1424[3400 1249 3400 1000!3400 1000[3400 751 3048 575!3048 575[#AD1.D8 #1B4.52 2400 407.5!2400 407.5|2400 0!2400 0|4400 0!4400 0|4400 2000",
                )],
            ),
        ],
    );
    check(
        "cb_crop3",
        punch3(),
        &[0, 1, 2],
        Combine::Crop,
        vec![
            legacy(
                &["#FF0000"],
                false,
                &[(
                    0,
                    1,
                    0,
                    "!2000 1592.5[#65D.F7 #61B.7B 1351 1424!1351 1424[1000 1249 1000 1000!1000 1000[1000 751 1351 575!1351 575[#65D.F7 #1B4.5 2000 407.5!2000 407.5|2000 1592.5",
                )],
            ),
            legacy(
                &["#00FF00"],
                false,
                &[(
                    0,
                    1,
                    0,
                    "!3048 575[3400 751 3400 1000!3400 1000[3400 1249 3048 1424!3048 1424[#AD1.D8 #61B.79 2400 1592.5!2400 1592.5|2400 407.5!2400 407.5[#AD1.D8 #1B4.52 3048 575",
                )],
            ),
        ],
    );
}

#[test]
fn arrange_like_legacy() {
    use ide_geom::xfl::Paint;
    let frame = FramePath {
        timeline: TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        group: Vec::new(),
    };
    // Bounds from the shapes' edges (the app uses legacy 5.5's element bounds).
    let bounds = |e: &PageElement| match e {
        PageElement::Shape(s) => {
            let m = ide_geom::xfl::from_shape(s);
            let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
            m.edges
                .iter()
                .fold(None, |b: Option<(f64, f64, f64, f64)>, e| {
                    let (x0, y0, x1, y1) = e.seg.hull_box();
                    let r = (x0 as f64 / k, y0 as f64 / k, x1 as f64 / k, y1 as f64 / k);
                    Some(b.map_or(r, |b| {
                        (b.0.min(r.0), b.1.min(r.1), b.2.max(r.2), b.3.max(r.3))
                    }))
                })
        }
        _ => None,
    };
    // A grey raw rectangle, then red, green and blue drawing objects (x spans in px).
    let doc = |spans: [(i64, i64); 3]| {
        let mut d = Document::new_blank("t");
        let run = |d: &mut Document, c: Command| {
            History::default().run(d, "x", c).unwrap();
        };
        let c = draw_on_frame(
            &d,
            &frame,
            &ide_geom::ops::rect(0, 0, 6000, 6000, 1, 0),
            Some(&Paint::solid("#888888")),
            None,
        )
        .unwrap();
        run(&mut d, c);
        for ((a, b), col) in spans.into_iter().zip(["#FF0000", "#00FF00", "#0000FF"]) {
            let r = ide_geom::ops::rect(a * 20, 200, b * 20, 1200, 1, 0);
            let c = draw_object(&d, &frame, &r, Some(&Paint::solid(col)), None).unwrap();
            run(&mut d, c);
        }
        d
    };
    let colours = |d: &Document| -> Vec<String> {
        frame_ref(d, &frame)
            .unwrap()
            .elements
            .as_ref()
            .unwrap()
            .iter()
            .map(|e| match e {
                PageElement::Shape(s) => s
                    .fills
                    .as_ref()
                    .and_then(|l| l.iter().next())
                    .and_then(|f| match &f.fill {
                        Some(ide_model::style::Fill::Solid(c)) => c.color.clone(),
                        _ => None,
                    })
                    .unwrap_or_default()[1..3]
                    .to_owned(),
                _ => "?".into(),
            })
            .collect()
    };
    let apart = [(10, 60), (110, 160), (210, 260)];
    let chain = [(10, 60), (40, 90), (70, 120)];
    let skip = [(10, 60), (110, 160), (40, 90)];
    // (scenario, objects, selected element indices, op, legacy 5.5's order bottom to top as the
    // first two hex digits of each colour)
    for (name, spans, sel, op, want) in [
        (
            "ar_front",
            apart,
            vec![1],
            Arrange::Front,
            ["88", "00", "00", "FF"],
        ),
        (
            "ar_back",
            apart,
            vec![3],
            Arrange::Back,
            ["88", "00", "FF", "00"],
        ),
        (
            "ar_backward",
            apart,
            vec![1],
            Arrange::Backward,
            ["88", "FF", "00", "00"],
        ),
        (
            "ar_forward",
            apart,
            vec![2],
            Arrange::Forward,
            ["88", "FF", "00", "00"],
        ),
        (
            "ar2_forward_ov",
            chain,
            vec![1],
            Arrange::Forward,
            ["88", "00", "FF", "00"],
        ),
        (
            "ar2_forward_skip",
            skip,
            vec![1],
            Arrange::Forward,
            ["88", "00", "00", "FF"],
        ),
        (
            "ar2_backward_skip",
            skip,
            vec![3],
            Arrange::Backward,
            ["88", "00", "FF", "00"],
        ),
        (
            "ar2_backward_ov",
            chain,
            vec![3],
            Arrange::Backward,
            ["88", "FF", "00", "00"],
        ),
        (
            "ar2_multi_front",
            chain,
            vec![1, 2],
            Arrange::Front,
            ["88", "00", "FF", "00"],
        ),
        (
            "ar2_multi_back",
            chain,
            vec![2, 3],
            Arrange::Back,
            ["88", "00", "00", "FF"],
        ),
        (
            "ar2_multi_forward",
            chain,
            vec![1, 2],
            Arrange::Forward,
            ["88", "00", "FF", "00"],
        ),
    ] {
        let mut d = doc(spans);
        let at = |i: usize| bounds(&ik_follow::shown(&d, &frame, i, 0)?);
        if let Some((c, _)) = arrange(&d, &frame, &sel, op, at).unwrap() {
            History::default().run(&mut d, "x", c).unwrap();
        }
        assert_eq!(colours(&d), want, "{name}");
    }
}

#[test]
fn group_ungroup_break_apart_like_legacy() {
    use ide_geom::xfl::{Paint, Pen};
    let frame = FramePath {
        timeline: TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        group: Vec::new(),
    };
    let red = Paint::solid("#FF0000");
    let blue = Paint::solid("#0000FF");
    let black = Pen {
        paint: Paint::solid("#000000"),
        weight: 1.0,
        caps: None,
        joints: None,
        style: None,
        more: Default::default(),
    };
    let kinds = |d: &Document| -> Vec<String> {
        list_ref(d, &frame)
            .flatten()
            .map(|l| {
                l.items
                    .iter()
                    .map(|it| match it {
                        ide_model::Item::Typed(PageElement::Shape(s))
                            if s.is_drawing_object == Some(true) =>
                        {
                            "object".into()
                        }
                        ide_model::Item::Typed(PageElement::Shape(_)) => "shape".into(),
                        ide_model::Item::Typed(PageElement::Group(g)) => {
                            format!("group({})", g.members.as_ref().map_or(0, |m| m.items.len()))
                        }
                        _ => "other".into(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let run = |d: &mut Document, f: &dyn Fn(&Document) -> Command| {
        let c = f(d);
        History::default().run(d, "x", c).unwrap();
    };
    let rect = ide_geom::ops::rect;
    let oval = ide_geom::ops::oval;
    // gr_shape: the frame's shape and a drawing object grouped.
    let mut d = Document::new_blank("t");
    run(&mut d, &|d| {
        draw_on_frame(
            d,
            &frame,
            &rect(0, 0, 2000, 2000, 1, 1),
            Some(&red),
            Some(&black),
        )
        .unwrap()
    });
    run(&mut d, &|d| {
        draw_object(
            d,
            &frame,
            &oval(4000, 0, 6000, 2000, 1, 1),
            Some(&blue),
            Some(&black),
        )
        .unwrap()
    });
    assert_eq!(kinds(&d), ["shape", "object"]);
    run(&mut d, &|d| group(d, &frame, &[0, 1]).unwrap());
    assert_eq!(kinds(&d), ["group(2)"]);
    // gr_ungroup: back, the raw shape merged into the frame's shape.
    run(&mut d, &|d| ungroup(d, &frame, 0).unwrap());
    assert_eq!(kinds(&d), ["shape", "object"]);
    // ba_group: a group of two drawing objects breaks into the two.
    let mut d = Document::new_blank("t");
    run(&mut d, &|d| {
        draw_object(d, &frame, &rect(0, 0, 2000, 2000, 1, 0), Some(&red), None).unwrap()
    });
    run(&mut d, &|d| {
        draw_object(
            d,
            &frame,
            &rect(1000, 1000, 3000, 3000, 1, 0),
            Some(&blue),
            None,
        )
        .unwrap()
    });
    run(&mut d, &|d| group(d, &frame, &[0, 1]).unwrap());
    run(&mut d, &|d| break_apart(d, &frame, 0).unwrap());
    assert_eq!(kinds(&d), ["object", "object"]);
    // ba_object: a drawing object broken apart covers the shape under it.
    let mut d = Document::new_blank("t");
    run(&mut d, &|d| {
        draw_on_frame(d, &frame, &rect(0, 0, 2000, 2000, 1, 0), Some(&red), None).unwrap()
    });
    run(&mut d, &|d| {
        draw_object(
            d,
            &frame,
            &rect(1000, 1000, 3000, 3000, 1, 0),
            Some(&blue),
            None,
        )
        .unwrap()
    });
    run(&mut d, &|d| break_apart(d, &frame, 1).unwrap());
    assert_eq!(kinds(&d), ["shape"]);
    let (_, _, shape, map) = merge_state(&d, &frame).unwrap();
    assert!(map.check().is_empty());
    let k = 20.0 * ide_geom::seg::PER_TWIP as f64;
    let faces = map.faces();
    let color = |x: f64, y: f64| {
        let i = ide_geom::ops::fill_at(&map, &faces, (x * k, y * k));
        shape
            .fills
            .as_ref()
            .and_then(|l| l.iter().find(|f| f.index == Some(i)))
            .and_then(|f| match &f.fill {
                Some(ide_model::style::Fill::Solid(c)) => c.color.clone(),
                _ => None,
            })
    };
    assert_eq!(color(25.0, 25.0).as_deref(), Some("#FF0000"));
    assert_eq!(color(75.0, 75.0).as_deref(), Some("#0000FF"));
    assert_eq!(color(125.0, 125.0).as_deref(), Some("#0000FF"));
    // gr_part: a selected part cut out into a group on top.
    let mut d = Document::new_blank("t");
    run(&mut d, &|d| {
        draw_on_frame(
            d,
            &frame,
            &rect(0, 0, 2000, 2000, 1, 1),
            Some(&red),
            Some(&black),
        )
        .unwrap()
    });
    run(&mut d, &|d| {
        draw_on_frame(
            d,
            &frame,
            &rect(4000, 0, 6000, 2000, 1, 0),
            Some(&blue),
            None,
        )
        .unwrap()
    });
    let map = merge_map(&d, &frame).unwrap();
    let part = ide_geom::select::pick_all(&map, (50.0 * k, 50.0 * k), 4.0 * k).unwrap();
    run(&mut d, &|d| group_part(d, &frame, &part).unwrap());
    assert_eq!(kinds(&d), ["shape", "group(1)"]);
    assert_eq!(merge_map(&d, &frame).unwrap().edges.len(), 4);
}

/// The Eyedropper: a stroke near the point, else the fill there.
#[test]
fn eyedropper_samples_fills_and_strokes() {
    use ide_geom::xfl::{GradientPaint, Paint, Pattern, Pen};
    let mut d = Document::new_blank("t");
    let frame = FramePath {
        timeline: TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        group: Vec::new(),
    };
    let g = Paint {
        pattern: Some(Pattern::Gradient(GradientPaint::two(
            true, "#FF0000", "#0000FF",
        ))),
        ..Paint::solid("#FF0000")
    };
    let pen = Pen {
        paint: Paint::solid("#00FF00"),
        weight: 3.0,
        caps: None,
        joints: None,
        style: None,
        more: Default::default(),
    };
    let c = draw_on_frame(
        &d,
        &frame,
        &ide_geom::ops::rect(0, 0, 2000, 2000, 1, 1),
        Some(&g),
        Some(&pen),
    )
    .unwrap();
    History::default().run(&mut d, "Rectangle", c).unwrap();
    let path = ElementPath {
        timeline: TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        element: vec![0],
    };
    assert_eq!(
        sample_at(&d, &path, (100.0, 1.0), 3.0),
        Some(Sample::Stroke(pen))
    );
    let Some(Sample::Fill(f, _)) = sample_at(&d, &path, (50.0, 50.0), 3.0) else {
        panic!("no fill")
    };
    assert_eq!(f.pattern, g.pattern);
    assert_eq!(sample_at(&d, &path, (300.0, 300.0), 3.0), None);
}

/// Gradient Transform: the fill under a point, moved and rotated, written back; undo.
#[test]
fn gradient_transform_edits_one_fill() {
    use ide_geom::xfl::{GradientPaint, Paint, Pattern};
    let mut d = Document::new_blank("t");
    let frame = FramePath {
        timeline: TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        group: Vec::new(),
    };
    let g = Paint {
        pattern: Some(Pattern::Gradient(GradientPaint::two(
            false, "#FF0000", "#0000FF",
        ))),
        ..Paint::solid("#FF0000")
    };
    let c = draw_on_frame(
        &d,
        &frame,
        &ide_geom::ops::rect(500, 2980, 2500, 4180, 1, 0),
        Some(&g),
        None,
    )
    .unwrap();
    let mut h = History::default();
    h.run(&mut d, "Rectangle", c).unwrap();
    let before = dom_bytes(&d);
    let path = ElementPath {
        timeline: TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        element: vec![0],
    };
    assert!(
        fill_frame_at(&d, &path, (500.0, 500.0)).is_none(),
        "nothing there"
    );
    let (index, f) = fill_frame_at(&d, &path, (75.0, 179.0)).unwrap();
    assert_eq!(f.centre, (75.0, 179.0));
    let edited = f.moved(10.0, 0.0).rotated((135.0, 179.0), (85.0, 229.0));
    let c = set_fill_frame(&d, &path, index, edited).unwrap();
    h.run(&mut d, "Gradient Transform", c).unwrap();
    let (_, g2) = fill_frame_at(&d, &path, (75.0, 179.0)).unwrap();
    assert_eq!(g2.centre, (85.0, 179.0));
    assert!(
        g2.ex.0.abs() < 0.01 && (g2.ex.1 - 50.0).abs() < 0.01,
        "{g2:?}"
    );
    h.undo(&mut d).unwrap();
    assert_eq!(dom_bytes(&d), before);
}

/// Gradient Transform's focal handle: the ratio written as legacy 5.5 writes it.
#[test]
fn gradient_transform_writes_the_focal_point() {
    use ide_geom::xfl::{GradientPaint, Paint, Pattern};
    let mut d = Document::new_blank("t");
    let frame = FramePath {
        timeline: TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        group: Vec::new(),
    };
    let g = Paint {
        pattern: Some(Pattern::Gradient(GradientPaint::two(
            true, "#FFFF00", "#008000",
        ))),
        ..Paint::solid("#FFFF00")
    };
    let c = draw_on_frame(
        &d,
        &frame,
        &ide_geom::ops::rect(4000, 2400, 6000, 4400, 1, 0),
        Some(&g),
        None,
    )
    .unwrap();
    let mut h = History::default();
    h.run(&mut d, "Rectangle", c).unwrap();
    let path = ElementPath {
        timeline: TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        element: vec![0],
    };
    let (index, f) = fill_frame_at(&d, &path, (250.0, 170.0)).unwrap();
    assert_eq!(f.focal, 0.0);
    let r = f.ex.0.hypot(f.ex.1);
    let c = set_fill_frame(&d, &path, index, f.focal_to((250.0 + 0.269 * r, 170.0))).unwrap();
    h.run(&mut d, "Gradient Transform", c).unwrap();
    let xml = String::from_utf8_lossy(&dom_bytes(&d)).into_owned();
    assert!(
        xml.contains(r#"focalPointRatio="0.266666666666667""#),
        "{}",
        &xml[xml.find("RadialGradient").unwrap_or(0)..][..200]
    );
    assert_eq!(
        fill_frame(&d, &path, index).unwrap().focal,
        0.266666666666667
    );
}

/// Convert Lines to Fills on a stroked rectangle (legacy 5.5 scenario c_rect): a red fill inside a
/// black ring, no strokes; undo puts the file back.
#[test]
fn convert_lines_to_fills_like_legacy() {
    use ide_geom::xfl::{Paint, Pen};
    let mut d = Document::new_blank("t");
    let original = dom_bytes(&d);
    let frame = FramePath {
        timeline: TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        group: Vec::new(),
    };
    let red = Paint {
        color: "#FF0000".into(),
        alpha: 1.0,
        pattern: None,
    };
    let black = Pen {
        paint: Paint {
            color: "#000000".into(),
            alpha: 1.0,
            pattern: None,
        },
        weight: 4.0,
        caps: None,
        joints: None,
        style: None,
        more: Default::default(),
    };
    let mut h = History::default();
    let c = draw_on_frame(
        &d,
        &frame,
        &ide_geom::ops::rect(0, 0, 2000, 2000, 1, 1),
        Some(&red),
        Some(&black),
    )
    .unwrap();
    h.run(&mut d, "Rectangle", c).unwrap();
    let c = convert_lines_to_fills(&d, &frame, None).unwrap().unwrap();
    h.run(&mut d, "Convert Lines to Fills", c).unwrap();
    let xml = String::from_utf8(dom_bytes(&d)).unwrap();
    assert!(!xml.contains("StrokeStyle"), "{xml}");
    assert!(xml.contains("<SolidColor color=\"#FF0000\"/>"), "{xml}");
    let m = merge_map(&d, &frame).unwrap();
    assert_eq!(m.edges.len(), 16);
    assert!(m.edges.iter().all(|e| e.stroke == 0));
    // Nothing left to convert.
    assert!(convert_lines_to_fills(&d, &frame, None).unwrap().is_none());
    h.undo(&mut d).unwrap();
    h.undo(&mut d).unwrap();
    assert_eq!(dom_bytes(&d), original);
}

/// Merge drawing through the command, as legacy 5.5 does it: the frame's shape, its styles and its
/// edges; undo puts the file back.
#[test]
fn draw_two_rectangles_like_legacy() {
    use ide_geom::xfl::Paint;
    let mut d = Document::new_blank("t");
    let original = dom_bytes(&d);
    let frame = FramePath {
        timeline: TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        group: Vec::new(),
    };
    let red = Paint {
        color: "#FF0000".into(),
        alpha: 1.0,
        pattern: None,
    };
    let blue = Paint {
        color: "#0000FF".into(),
        alpha: 1.0,
        pattern: None,
    };
    let mut h = History::default();
    let c = draw_on_frame(
        &d,
        &frame,
        &ide_geom::ops::rect(0, 0, 2000, 2000, 1, 0),
        Some(&red),
        None,
    )
    .unwrap();
    h.run(&mut d, "Rectangle", c).unwrap();
    let c = draw_on_frame(
        &d,
        &frame,
        &ide_geom::ops::rect(1000, 1000, 3000, 3000, 1, 0),
        Some(&blue),
        None,
    )
    .unwrap();
    h.run(&mut d, "Rectangle", c).unwrap();
    let xml = String::from_utf8(dom_bytes(&d)).unwrap();
    let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let shape = squash(&xml[xml.find("<DOMShape").unwrap()..xml.find("</DOMShape>").unwrap()]);
    // Legacy 5.5's edges, in its order.
    let want = squash(
        r##"<DOMShape>
            <fills>
              <FillStyle index="1"> <SolidColor color="#FF0000"/> </FillStyle>
              <FillStyle index="2"> <SolidColor color="#0000FF"/> </FillStyle>
            </fills>
            <edges>"##,
    );
    assert!(shape.starts_with(&want), "{shape}");
    let m = ide_geom::xfl::from_shape(match element(&d, &path(vec![0])) {
        Some(PageElement::Shape(s)) => s,
        _ => panic!(),
    });
    let legacy = ide_geom::Map {
        edges: ide_geom::ops::draw(
            &ide_geom::ops::rect(0, 0, 2000, 2000, 1, 0),
            &ide_geom::ops::rect(1000, 1000, 3000, 3000, 2, 0),
        )
        .edges,
    };
    assert_eq!(
        ide_geom::ops::canonical(&m),
        ide_geom::ops::canonical(&legacy)
    );
    h.undo(&mut d).unwrap();
    h.undo(&mut d).unwrap();
    assert_eq!(dom_bytes(&d), original);
    // The bucket fills a closed area.
    let c = draw_on_frame(
        &d,
        &frame,
        &ide_geom::ops::rect(0, 0, 2000, 2000, 0, 1),
        None,
        Some(&ide_geom::xfl::Pen {
            paint: blue.clone(),
            weight: 1.0,
            caps: None,
            joints: None,
            style: None,
            more: Default::default(),
        }),
    )
    .unwrap();
    apply(&mut d, &c).unwrap();
    assert!(
        paint_frame(&d, &frame, (500.0, 500.0), &red)
            .unwrap()
            .is_none()
    );
    let c = paint_frame(&d, &frame, (50.0, 50.0), &red)
        .unwrap()
        .unwrap();
    apply(&mut d, &c).unwrap();
    let xml = String::from_utf8(dom_bytes(&d)).unwrap();
    assert!(
        xml.contains(r#"fillStyle1="1" strokeStyle="1""#)
            || xml.contains(r#"fillStyle0="1" strokeStyle="1""#),
        "{xml}"
    );
}
