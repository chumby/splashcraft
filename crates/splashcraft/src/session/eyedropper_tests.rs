//! Tests of `session.rs`.

use super::*;

/// A line dragged with the Subselection tool takes its whole outline and fill along, the selected
/// anchor too; another shape stays.
#[test]
fn subselection_moves_an_outline() {
    use ide_geom::Pt;
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.stroke = None;
    s.fill = Some(ide_geom::xfl::Paint::solid("#FF0000"));
    for (x, y, r, b) in [(40, 40, 100, 100), (240, 80, 340, 120)] {
        let m = ide_geom::ops::rect(x * 20, y * 20, r * 20, b * 20, 1, 1);
        s.draw_shape("Rectangle", &m).unwrap();
    }
    let tl = s.current().timeline.clone();
    let path = s.path(s.renderer.selectable(&tl, 0)[0]);
    s.subsel = Some((path.clone(), Some(Pt::twips(800, 800))));
    let map = |s: &Session| ide_command::shape_map(&s.doc, &path).unwrap().0;
    let k = 20.0 * 256.0;
    let edge = ide_geom::select::edge_at(&map(&s), (70.0 * k, 100.0 * k), 256.0).unwrap();
    s.move_outline(edge, (70.0, 100.0), (80.0, 120.0)).unwrap();
    let mut v = ide_geom::select::vertices(&map(&s));
    v.sort_unstable();
    let mut want: Vec<Pt> = [
        (50, 60),
        (110, 60),
        (50, 120),
        (110, 120),
        (240, 80),
        (340, 80),
        (240, 120),
        (340, 120),
    ]
    .map(|(x, y)| Pt::twips(x * 20, y * 20))
    .to_vec();
    want.sort_unstable();
    assert_eq!(v, want);
    assert_eq!(s.subsel, Some((path, Some(Pt::twips(1000, 1200)))));
}

/// Text, and Shift.
#[test]
fn eyedropper_on_text_and_with_shift() {
    use ide_geom::xfl::Paint;
    let mut s = Session::new("t".into(), Document::new_blank("t"), None);
    s.stroke = None;
    s.fill = Some(Paint::solid("#0000CC"));
    s.draw_shape(
        "Rectangle",
        &ide_geom::ops::rect(400, 2600, 2000, 4000, 1, 1),
    )
    .unwrap();
    s.run_jsfl(
            "var d = fl.getDocumentDOM();\n\
             d.addNewText({left: 300, top: 130, right: 440, bottom: 160});\n\
             d.setTextString('Green one');\n\
             d.setElementTextAttr('size', 26); d.setElementTextAttr('fillColor', '#009900');\n\
             d.setElementTextAttr('letterSpacing', 2); d.setElementTextAttr('alignment', 'center');\n\
             d.selectNone();",
        ).unwrap();
    let find = |s: &Session, text: bool| {
        let tl = s.current().timeline.clone();
        s.renderer.selectable(&tl, 0).into_iter().find(|er| {
            matches!(
                ide_command::element(&s.doc, &s.path(*er)),
                Some(PageElement::Text(_))
            ) == text
        })
    };
    let (shape, text) = (find(&s, false), find(&s, true));
    assert!(shape.is_some() && text.is_some());
    s.stroke = Some(ide_geom::xfl::Pen {
        paint: Paint::solid("#000000"),
        weight: 3.0,
        caps: None,
        joints: None,
        style: None,
        more: Default::default(),
    });
    s.text_tool.attrs.letter_spacing = None;
    s.text_tool.attrs.size = Some(12.0);
    // Shift on the fill: both colours, the stroke's weight and the tool kept.
    s.tool = Tool::Eyedropper;
    s.eyedrop((60.0, 165.0), shape, 4.0, true);
    assert_eq!(s.fill, Some(Paint::solid("#0000CC")));
    let pen = s.stroke.clone().unwrap();
    assert_eq!((pen.paint, pen.weight), (Paint::solid("#0000CC"), 3.0));
    assert_eq!(s.tool, Tool::Eyedropper);
    // On the text: the Text tool with its style but the letter spacing.
    s.eyedrop((320.0, 145.0), text, 4.0, false);
    assert_eq!(s.tool, Tool::Text);
    assert_eq!(s.fill, Some(Paint::solid("#009900")));
    let a = &s.text_tool.attrs;
    assert_eq!((a.size, a.letter_spacing), (Some(26.0), None));
    assert_eq!(a.alignment.as_deref(), Some("center"));
    assert_eq!(a.fill_color.as_deref(), Some("#009900"));
}
