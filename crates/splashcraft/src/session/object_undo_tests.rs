//! Tests of `session.rs`.

use super::*;

fn labels(s: &Session) -> Vec<String> {
    s.history.done().iter().map(|x| x.label.clone()).collect()
}

fn session(object: bool) -> Session {
    let mut s = Session::new("t.fla".into(), Document::new_blank("t.fla"), None);
    s.object_undo = object;
    s.sync_history();
    s
}

/// A rectangle drawn on the timeline being edited (twips from `at`), selected.
fn rect(s: &mut Session, at: i64) {
    s.draw_shape(
        "Rectangle",
        &ide_geom::ops::rect(at, at, at + 800, at + 600, 1, 1),
    )
    .unwrap();
    let tl = s.current().timeline.clone();
    s.selection = s.renderer.selectable(&tl, 0);
}

/// As legacy 5.5 did it: the stage's and the symbol's steps on lists of
/// their own; Undo of Convert to Symbol leaves the symbol in the library; library and scene changes
/// aren't steps, and the lists follow a renamed symbol and new scenes.
#[test]
fn object_level_undo_as_legacy() {
    let mut s = session(true);
    rect(&mut s, 0);
    s.move_selection(20.0, 0.0);
    s.convert_to_symbol(
        "Sym",
        ide_command::symbol::Kind::MovieClip,
        ide_command::symbol::Registration { col: 1, row: 1 },
        1,
    )
    .unwrap();
    assert_eq!(labels(&s), ["Rectangle", "Move", "Convert to Symbol"]);
    s.edit_symbol("Sym");
    assert!(!s.history.can_undo());
    rect(&mut s, 2000);
    assert_eq!(labels(&s), ["Rectangle"]);
    s.exit_to(0);
    assert_eq!(labels(&s), ["Rectangle", "Move", "Convert to Symbol"]);
    // Undo on the stage: the shape back, the symbol kept (and its own step).
    s.undo();
    assert!(s.doc.timeline(&TimelineRef::Symbol("Sym".into())).is_some());
    s.redo();
    // Library changes: no steps, nothing forgotten.
    s.library_action(LibraryAction::NewFolder).unwrap();
    s.library_action(LibraryAction::Rename("Sym".into(), "Sym2".into()))
        .unwrap();
    assert_eq!(labels(&s), ["Rectangle", "Move", "Convert to Symbol"]);
    s.edit_symbol("Sym2");
    assert_eq!(labels(&s), ["Rectangle"]);
    s.undo();
    let sym = s.doc.timeline(&TimelineRef::Symbol("Sym2".into())).unwrap();
    let n = |t: &ide_model::Timeline| {
        t.layers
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
            .map_or(0, |e| e.len())
    };
    assert_eq!(n(sym), 1);
    s.exit_to(0);
    // A new scene: not a step, and a list of its own.
    s.scene_action(SceneAction::Add).unwrap();
    assert_eq!(s.current_scene(), 1);
    assert!(!s.history.can_undo());
    rect(&mut s, 0);
    s.go_to_scene(0);
    assert_eq!(labels(&s), ["Rectangle", "Move", "Convert to Symbol"]);
    // A scene added before it: Scene 2's list moves with it to Scene 3.
    s.go_to_scene(0);
    s.scene_action(SceneAction::Add).unwrap();
    s.go_to_scene(2);
    assert_eq!(labels(&s), ["Rectangle"]);
    // Document settings: not a step either.
    s.go_to_scene(0);
    let mut d = ide_command::DocumentSettings::of(&s.doc.dom);
    d.frame_rate = 12.0;
    s.document_edit("Document Settings", Command::SetDocument(d))
        .unwrap();
    assert_eq!(labels(&s), ["Rectangle", "Move", "Convert to Symbol"]);
}

/// Document-level Undo (the default): one list, library and scene changes steps on it;
/// switching to Object-level forgets it.
#[test]
fn document_level_undo_one_list() {
    let mut s = session(false);
    rect(&mut s, 0);
    s.library_action(LibraryAction::NewFolder).unwrap();
    s.scene_action(SceneAction::Add).unwrap();
    assert_eq!(labels(&s), ["Rectangle", "New Folder", "Add Scene"]);
    s.object_undo = true;
    s.sync_history();
    assert!(!s.history.can_undo());
}
