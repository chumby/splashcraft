/// Listeners outlive their script: the engine is told what happens, and another script can
/// remove them by id. One that throws doesn't keep the next from being called.
#[test]
fn listeners_outlive_their_script() {
    use ide_jsfl::{Engine, events};
    let mut a = Engine::new(
        ide_jsfl::default_host(),
        None,
        Vec::new(),
        Default::default(),
    );
    a.eval(
        "var id = fl.addEventListener('frameChanged', function () { nothing.here(); });\n\
         fl.addEventListener('frameChanged', function () {\n\
           fl.trace('frame ' + fl.getDocumentDOM().getTimeline().currentFrame); });\n\
         fl.addEventListener('mouseMove', function () { fl.trace('at ' + fl.tools.penLoc.x); });\n\
         fl.trace(id);",
    )
    .unwrap();
    let id: u32 = a.outcome().output.trim().parse().unwrap();
    assert!(events::listens(a.id(), Some("mouseMove")));
    assert!(!events::listens(a.id(), Some("documentNew")));
    let doc = || ("one.fla".to_owned(), ide_model::Document::new_blank("one"));
    let start = |frame| ide_jsfl::edit::Start {
        timeline: Some(ide_model::TimelineRef::Scene(0)),
        frame,
        doc: Some(0),
        ..Default::default()
    };
    a.follow(
        Some(vec![doc()]),
        Some(start(3)),
        Default::default(),
        Some((12.0, 5.0)),
    );
    a.fire("frameChanged");
    a.fire("mouseMove");
    // The same documents, the playhead moved.
    a.follow(None, Some(start(7)), Default::default(), None);
    a.fire("frameChanged");
    let out = a.outcome();
    assert_eq!(out.output, "frame 3\nat 12\nframe 7\n");
    assert_eq!(out.places, [None], "nothing moved by the listeners");
    let mut b = Engine::new(
        ide_jsfl::default_host(),
        None,
        Vec::new(),
        Default::default(),
    );
    b.eval(&format!(
        "fl.trace(fl.removeEventListener('frameChanged', {})); \
         fl.trace(fl.removeEventListener('frameChanged', {id}));",
        id + 1
    ))
    .unwrap();
    assert_eq!(b.outcome().output.lines().count(), 2);
    let owner = a.id();
    assert!(!events::listens(owner, Some("nothing")));
    drop(a);
    assert!(!events::listens(owner, None));
}
