//! Legacy 5.5's own behavior definitions (copied from its per-user `Configuration/Behaviors`;
//! not in the repository): every one parses, has its marker
//! comment, and its dialog is one XMLUI draws. And the Strings panel's data.

/// The Strings panel on a dynamic text field, against legacy 5.5's st1: the ID lands after
/// `selected`, switching the stage language shows that language's string.
#[test]
fn strings_panel_as_legacy() {
    use ide_command::strings::{self, Settings, Table};
    let out = ide_jsfl::run(
        r#"var d = fl.createDocument("timeline");
d.addNewText({left: 20, top: 20, right: 200, bottom: 40}, "Hello strings");
d.selectAll(); d.setElementProperty("textType", "dynamic"); d.selectNone();"#,
        Box::new(ide_jsfl::LocalFiles),
    );
    assert_eq!(out.error, None, "{}", out.output);
    let mut d = out.documents.last().unwrap().1.clone();
    let path = ide_command::ElementPath {
        timeline: ide_model::TimelineRef::Scene(0),
        layer: 0,
        keyframe: 0,
        element: vec![0],
    };
    let set = Settings {
        languages: vec!["en (English)".into(), "de (German)".into()],
        default: Some("en (English)".into()),
        stage: Some("en".into()),
        ..Default::default()
    };
    let c = strings::set_settings(&set);
    ide_command::apply(&mut d, &c).unwrap();
    let c = strings::apply(&d, &path, "IDS_HELLO", "Hello strings").unwrap();
    ide_command::apply(&mut d, &c).unwrap();
    let xml = String::from_utf8(d.save().get("DOMDocument.xml").unwrap().to_vec()).unwrap();
    assert!(
        xml.contains(r#"<DOMDynamicText selected="true" localizationStringID="IDS_HELLO""#)
            || xml.contains(r#"<DOMDynamicText localizationStringID="IDS_HELLO""#),
        "{xml}"
    );
    assert_eq!(strings::id_fields(&d).len(), 1);
    let mut t = Table::default();
    t.set("IDS_HELLO", "en", "Hello strings");
    t.set("IDS_HELLO", "de", "Hallo");
    let c = strings::set_stage_language(&d, &t, "de");
    ide_command::apply(&mut d, &c).unwrap();
    let Some(ide_model::PageElement::Text(x)) = ide_command::element(&d, &path) else {
        panic!()
    };
    let s: String = ide_command::text::chars(x).iter().map(|c| c.0).collect();
    assert_eq!(s, "Hallo");
    assert_eq!(d.dom.language_for_stage.as_deref(), Some("de"));
}
