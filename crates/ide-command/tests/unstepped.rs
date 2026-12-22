//! What changes without History steps (Publish Settings, SWF HISTORY, File Info, guides, the
//! grid) stays when Undo and Redo put a whole document back, and with the Strings commands.

use ide_command::{Command, History, ViewSettings, WholeDocument, strings, swf_history, unstepped};
use ide_model::{Document, TimelineRef, xmp};
use std::sync::Arc;

fn change(doc: &mut Document, n: u64) {
    swf_history::add(doc, n, n as i64);
    unstepped::set_xmp(doc, Some(format!("packet {n}").into_bytes()));
    doc.publish_settings = None;
    let mut v = ViewSettings::of(doc);
    v.grid_spacing = (n as f64, 7.0);
    ide_command::apply(doc, &Command::SetView(v)).unwrap();
    let guides = vec![ide_model::Guide {
        vertical: true,
        at: n as f64,
    }];
    let timeline = TimelineRef::Scene(0);
    ide_command::apply(doc, &Command::SetGuides { timeline, guides }).unwrap();
}

fn check(doc: &Document, n: u64) {
    assert_eq!(swf_history::entries(doc)[0].size, n);
    assert_eq!(
        doc.other.get(xmp::PATH),
        Some(format!("packet {n}").as_bytes())
    );
    assert!(doc.publish_settings.is_none());
    assert_eq!(ViewSettings::of(doc).grid_spacing.0, n as f64);
    let tl = doc.timeline(&TimelineRef::Scene(0)).unwrap();
    assert_eq!(tl.guide_lines()[0].at, n as f64);
}

#[test]
fn undo_of_a_whole_document_keeps_them() {
    let mut doc = Document::new_blank("t");
    let old_rate = doc.dom.frame_rate;
    assert!(doc.publish_settings.is_some());
    let mut new = Document::new_blank("t");
    new.dom.frame_rate = Some(12.0);
    let mut h = History::default();
    h.run(
        &mut doc,
        "Revert",
        Command::ReplaceDocument(WholeDocument(Arc::new(new))),
    )
    .unwrap();
    change(&mut doc, 5);
    h.undo(&mut doc).unwrap();
    assert_eq!(doc.dom.frame_rate, old_rate);
    check(&doc, 5);
    change(&mut doc, 9);
    h.redo(&mut doc).unwrap();
    assert_eq!(doc.dom.frame_rate, Some(12.0));
    check(&doc, 9);
    // Nothing changed since: the document is the one before.
    let before = doc.save().files;
    h.run(
        &mut doc,
        "Revert",
        Command::ReplaceDocument(WholeDocument(Arc::new(Document::new_blank("t")))),
    )
    .unwrap();
    h.undo(&mut doc).unwrap();
    assert_eq!(doc.save().files, before);
}

#[test]
fn undo_of_the_strings_settings_keeps_them() {
    let mut doc = Document::new_blank("t");
    let mut h = History::default();
    let set = strings::Settings {
        languages: vec!["en (English)".into(), "de (German)".into()],
        ..Default::default()
    };
    h.run(&mut doc, "Strings Settings", strings::set_settings(&set))
        .unwrap();
    let c = strings::set_stage_language(&doc, &strings::Table::default(), "en");
    h.run(&mut doc, "Stage Language", c).unwrap();
    assert_eq!(strings::Settings::of(&doc).stage.as_deref(), Some("en"));
    change(&mut doc, 3);
    h.undo(&mut doc).unwrap();
    assert_eq!(strings::Settings::of(&doc).stage.as_deref(), Some("de"));
    h.undo(&mut doc).unwrap();
    assert!(strings::Settings::of(&doc).languages.is_empty());
    check(&doc, 3);
}
