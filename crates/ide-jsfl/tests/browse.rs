//! `fl.browseForFileURL` / `browseForFolderURL` through the host: the chosen path comes back as a
//! URI with spaces as `%20`, a folder's without a trailing slash; cancelling gives null, as does a
//! host without a user interface.

use ide_jsfl::files::{Browse, BrowseKind};

struct Picker {
    asked: std::rc::Rc<std::cell::RefCell<Vec<Browse>>>,
}

impl ide_jsfl::Host for Picker {
    fn read(&mut self, _: &str) -> Option<Vec<u8>> {
        None
    }
    fn write(&mut self, _: &str, _: &[u8], _: bool) -> bool {
        false
    }
    fn exists(&mut self, _: &str) -> bool {
        false
    }
    fn create_folder(&mut self, _: &str) -> bool {
        false
    }
    fn browse(&mut self, r: &Browse) -> Option<String> {
        self.asked.borrow_mut().push(r.clone());
        match (r.kind, r.title.as_str()) {
            (_, "Cancel") => None,
            (BrowseKind::Folder, _) => Some("/Users/me/browse/Sub Dir".into()),
            (BrowseKind::Save | BrowseKind::SaveDocument | BrowseKind::ExportMovie, _) => {
                Some("/Users/me/browse/New File.txt".into())
            }
            (BrowseKind::Open, _) => Some("/Users/me/browse/My File.txt".into()),
        }
    }
}

#[test]
fn browsing_asks_the_host() {
    let asked = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let out = ide_jsfl::run(
        r#"
        fl.trace(fl.browseForFileURL("open", "Open Title"));
        fl.trace(fl.browseForFileURL("select"));
        fl.trace(fl.browseForFileURL("save", "Save Title"));
        fl.trace(fl.browseForFileURL("open", "Cancel"));
        fl.trace(fl.browseForFolderURL("Folder Description"));
        fl.trace(fl.browseForFolderURL("Cancel"));
        "#,
        Box::new(Picker {
            asked: asked.clone(),
        }),
    );
    assert_eq!(out.error, None);
    assert_eq!(
        out.output.lines().collect::<Vec<_>>(),
        [
            "file:///Users/me/browse/My%20File.txt",
            "file:///Users/me/browse/My%20File.txt",
            "file:///Users/me/browse/New%20File.txt",
            "null",
            "file:///Users/me/browse/Sub%20Dir",
            "null",
        ]
    );
    let asked: Vec<(BrowseKind, String)> = asked
        .borrow()
        .iter()
        .map(|b| (b.kind, b.title.clone()))
        .collect();
    assert_eq!(
        asked,
        [
            (BrowseKind::Open, "Open Title".into()),
            (BrowseKind::Open, String::new()),
            (BrowseKind::Save, "Save Title".into()),
            (BrowseKind::Open, "Cancel".into()),
            (BrowseKind::Folder, "Folder Description".into()),
            (BrowseKind::Folder, "Cancel".into()),
        ]
    );
}

#[test]
fn without_a_user_interface_it_is_null() {
    let out = ide_jsfl::run(
        r#"fl.trace(fl.browseForFileURL("open") + " " + fl.browseForFolderURL());"#,
        Box::new(ide_jsfl::LocalFiles),
    );
    assert_eq!(out.output.trim(), "null null");
}
