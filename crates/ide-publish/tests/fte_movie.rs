//! Manual check of embedded CFF fonts in SWF Player: publish
//! FTE_DIR/Main.as as a new FP10.2 document's class with SplashCraft's built-in SWCs into FTE_OUT.
//! `FTE_DIR=… FTE_OUT=…/ours.swf cargo test -p ide-publish --test fte_movie -- --ignored`
use std::sync::Arc;

#[test]
#[ignore]
fn fte_movie() {
    let dir = std::path::PathBuf::from(std::env::var("FTE_DIR").unwrap());
    let mut doc = ide_model::Document::new_blank("fte");
    let ps = doc.publish_settings.as_ref().unwrap();
    let mut xml = String::from_utf8(ps.to_bytes()).unwrap();
    for (old, new) in [
        (
            "<DocumentClass></DocumentClass>",
            "<DocumentClass>Main</DocumentClass>",
        ),
        (
            "<LibraryPath>",
            "<LibraryPath>\n      <library-path-entry>\n        <swc-path>$(AppConfig)/ActionScript 3.0/flex_sdk/4.0.0/frameworks/libs/flex.swc</swc-path>\n        <linkage>merge</linkage>\n      </library-path-entry>",
        ),
    ] {
        assert_eq!(xml.matches(old).count(), 1);
        xml = xml.replacen(old, new, 1);
    }
    doc.publish_settings = Some(ide_xfl::xml::XmlDoc {
        root: ide_xfl::xml::parse(xml.as_bytes()).unwrap(),
        style: ps.style.clone(),
    });
    let opts = ide_publish::Options {
        fla_dir: Some(dir),
        as3_config: None,
        swf_name: Some("fte".into()),
        ..Default::default()
    };
    let p = ide_publish::publish(Arc::new(doc), &opts);
    for m in &p.messages {
        eprintln!(
            "{} {} {}",
            if m.error { "ERROR" } else { "note" },
            m.location,
            m.text
        );
    }
    std::fs::write(std::env::var("FTE_OUT").unwrap(), &p.swf).unwrap();
}
