//! Writes a document with Pen paths and their cubic source records (for checking that legacy 5.5
//! reads our `<Edge cubics>`): `pen_doc OUT.fla`. An open S curve, a closed filled shape with
//! smooth and corner points, and a drawing object.
use ide_geom::pen::{Anchor, cubic_records, shape};
use ide_geom::xfl::{Paint, Pen};

fn main() {
    let out = std::env::args().nth(1).expect("output path");
    let mut d = ide_model::Document::new_blank("pen");
    let mut h = ide_command::History::default();
    let frame = ide_command::FramePath {
        timeline: ide_model::TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        group: Vec::new(),
    };
    let tw = |x: f64, y: f64| (x * 20.0, y * 20.0);
    let smooth = |p: (f64, f64), h: (f64, f64)| Anchor {
        p: tw(p.0, p.1),
        cout: Some(tw(h.0, h.1)),
        cin: Some(tw(2.0 * p.0 - h.0, 2.0 * p.1 - h.1)),
    };
    let corner = |p: (f64, f64)| Anchor::corner(tw(p.0, p.1));
    let black = Pen {
        paint: Paint::solid("#000000"),
        weight: 2.0,
        caps: None,
        joints: None,
        style: None,
        more: Default::default(),
    };
    let red = Paint::solid("#FF0000");
    let tol = 10.0;
    let paths: Vec<(Vec<Anchor>, bool, bool)> = vec![
        // An open S: smooth points.
        (
            vec![
                smooth((50.0, 100.0), (90.0, 40.0)),
                smooth((150.0, 100.0), (190.0, 160.0)),
                smooth((250.0, 100.0), (290.0, 40.0)),
            ],
            false,
            false,
        ),
        // A closed filled shape: a corner, two smooth points and a line.
        (
            vec![
                corner((60.0, 200.0)),
                smooth((160.0, 180.0), (200.0, 190.0)),
                smooth((220.0, 280.0), (180.0, 320.0)),
                corner((60.0, 300.0)),
            ],
            true,
            false,
        ),
        // A drawing object.
        (
            vec![
                smooth((320.0, 200.0), (360.0, 150.0)),
                smooth((440.0, 250.0), (420.0, 320.0)),
                corner((320.0, 320.0)),
            ],
            true,
            true,
        ),
    ];
    for (a, closed, object) in paths {
        let fill = closed.then_some(&red);
        let m = shape(&a, closed, tol, u32::from(closed), 1);
        let cubics = cubic_records(&a, closed, tol);
        let c = if object {
            ide_command::draw_object_with(&d, &frame, &m, fill, Some(&black), &cubics)
        } else {
            ide_command::draw_on_frame_with(&d, &frame, &m, fill, Some(&black), &cubics)
        }
        .unwrap();
        h.run(&mut d, "Pen", c).unwrap();
    }
    let bytes = d.save().to_zip(ide_xfl::zip::DosTime::default());
    std::fs::write(&out, bytes).unwrap();
}
