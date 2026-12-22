//! Library operations against legacy 5.5. Each scenario in `data/library.txt` was made by legacy
//! 5.5 through JSFL, saved just before its library operations
//! (`pre`) and after them (`post`); `ops` lists them. We apply them to `pre` and compare the
//! `<symbols>` and `<folders>` lists, every symbol file (attributes in order, with times and IDs
//! left out, and its timeline's name) and every instance on the stage.

use ide_command::FramePath;
use ide_command::library::{self as lib, Linkage};
use ide_command::symbol::Kind;
use ide_model::{Document, TimelineRef};
use serde_json::Value;

mod common;
use common::library::{cases, load, summary};

fn run(doc: &Document, ops: &[Value]) -> Document {
    let mut doc = doc.clone();
    let now = 1_794_269_600;
    for op in ops {
        let a = op.as_array().unwrap();
        let st = |i: usize| a[i].as_str().unwrap();
        let c = match st(0) {
            "libnew" => {
                let name = st(2);
                let kind = Kind::of(st(1));
                lib::new_symbol(&doc, (!name.is_empty()).then_some(name), kind, now)
                    .unwrap()
                    .0
            }
            "libdup" => lib::duplicate(&doc, st(1), now).unwrap().0,
            "librename" => lib::rename(&doc, st(1), st(2), now).unwrap(),
            "libdel" => lib::delete(&doc, st(1)).unwrap(),
            "libfolder" => {
                let name = st(1);
                lib::new_folder(&doc, (!name.is_empty()).then_some(name), now)
                    .unwrap()
                    .0
            }
            "libmove" => lib::move_to_folder(&doc, st(1), st(2)).unwrap(),
            "libadd" => {
                // addItemToDocument puts it on the current layer (the top one here).
                let f = FramePath {
                    timeline: TimelineRef::Scene(0),
                    layer: 0,
                    keyframe: 0,
                    group: Vec::new(),
                };
                let at = (a[2].as_f64().unwrap(), a[3].as_f64().unwrap());
                lib::add_to_stage(&doc, &f, st(1), at).unwrap().0
            }
            "libprop" => match st(2) {
                "symbolType" => {
                    lib::set_properties(&doc, st(1), Some(Kind::of(st(3))), None, now).unwrap()
                }
                "linkageExportForAS" => lib::set_properties(
                    &doc,
                    st(1),
                    None,
                    Some(&Linkage {
                        export_for_as: a[3].as_bool().unwrap(),
                        export_in_first_frame: false,
                        class_name: st(1).to_owned(),
                        base_class: None,
                    }),
                    now,
                )
                .unwrap(),
                // Set with the export above.
                "linkageClassName" => continue,
                p => panic!("property {p}"),
            },
            o => panic!("op {o}"),
        };
        ide_command::apply(&mut doc, &c).unwrap();
    }
    doc
}

#[test]
fn library_as_legacy() {
    let cases = cases();
    assert_eq!(cases.len(), 13);
    let mut bad = Vec::new();
    for (name, case) in &cases {
        let pre = load(&case.pre);
        let ours = run(&pre, &case.ops);
        let (got, want) = (summary(&ours), summary(&load(&case.post)));
        if got != want {
            bad.push(format!(
                "{name}: {:?}\n--- ours\n{got}--- legacy
{want}",
                case.ops
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {} differ:\n{}",
        bad.len(),
        cases.len(),
        bad.join("\n")
    );
}

/// A rename gives the item a new itemID, as legacy 5.5 does; undoing it restores the old one.
#[test]
fn rename_new_id_and_undo() {
    let case = &cases()["ts_rename"];
    let pre = load(&case.pre);
    let c = lib::rename(&pre, "Box", "Crate", 1_794_269_600).unwrap();
    let mut doc = pre.clone();
    let inverse = ide_command::apply(&mut doc, &c).unwrap();
    let id = |d: &Document, p: &str| d.symbols[p].item.item_id.clone();
    assert_ne!(id(&doc, "LIBRARY/Crate.xml"), id(&pre, "LIBRARY/Box.xml"));
    ide_command::apply(&mut doc, &inverse).unwrap();
    assert_eq!(summary(&doc), summary(&pre));
    assert_eq!(doc.symbols, pre.symbols);
}
