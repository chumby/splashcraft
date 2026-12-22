//! A binary FLA's publish settings as legacy 5.5's `PublishSettings.xml`: the `Contents` key/value
//! strings (`Vector::Compress Movie` = `1`, …) written over legacy 5.5's settings for a new
//! document. docs/binary-fla.md "Publish settings" has the rules and what they rest on.

use ide_xfl::xml::{self, Element, Node};

/// Legacy 5.5's Publish Settings for a new document, `{stem}` standing for the file name.
const NEW: &str = include_str!("../../ide-model/src/new-PublishSettings.xml");

/// The AS3 compiler switches: binary files before FLA v10 store them as 0/1, legacy 5.5 as these
/// values (also summed in `AS3Flags`).
const AS3_SWITCHES: [(&str, u32); 3] =
    [("AS3Strict", 2), ("AS3Coach", 4), ("AS3AutoDeclare", 4096)];

/// `PublishSettings.xml` for a document named `stem` with these `Contents` properties (the
/// first value of each key counts).
pub fn settings(props: &[(String, String)], stem: &str) -> Vec<u8> {
    let mut x = xml::parse_document(NEW.replace("{stem}", &xml_text(stem)).as_bytes())
        .expect("the new-document publish settings parse");
    let Some(profile) = x.root.children.iter_mut().find_map(|n| match n {
        Node::Element(e) if e.name == "flash_profile" => Some(e),
        _ => None,
    }) else {
        return x.to_bytes();
    };
    // Files before FLA v10 have no ExternalPlayer: an SWF Player.
    set(profile, "PublishFlashProperties", "ExternalPlayer", "");
    let mut seen = std::collections::HashSet::new();
    let mut flags = None;
    for (k, v) in props {
        if !seen.insert(k.as_str()) {
            continue;
        }
        let Some((prefix, key)) = k.split_once("::") else {
            continue;
        };
        let group = match prefix {
            "Vector" => "PublishFlashProperties",
            "PublishProfileProperties" => {
                if key == "name" && !v.is_empty() {
                    profile.set_attr("name", v.as_str());
                }
                continue;
            }
            p if p.starts_with("Publish") && p.ends_with("Properties") => p,
            _ => continue,
        };
        let key = key.replace(' ', "");
        let mut v = v.clone();
        match (group, key.as_str()) {
            // Numbers in the binary file, words in legacy 5.5's XML; the library paths are legacy
            // 5.5's own; legacy 5.5 saves 1200 here for its 0.
            (_, "DefaultLibraryLinkage" | "RSLPreloaderMethod" | "AS3LibraryPaths")
            | (_, "AS3ExternalLibraryPaths" | "flashBitRate") => continue,
            // Empty: legacy 5.5's defaults.
            ("PublishHtmlProperties", "VersionInfo" | "ContentFilename" | "AlternateFilename")
                if v.is_empty() =>
            {
                continue;
            }
            ("PublishHtmlProperties", "VersionInfo") if !v.ends_with(';') => v.push(';'),
            ("PublishFlashProperties", "AS3Flags") => flags = v.trim().parse::<u32>().ok(),
            ("PublishFlashProperties", k) => {
                if let Some((_, bit)) = AS3_SWITCHES.iter().find(|(n, _)| *n == k) {
                    let on = v.trim() != "0" && !v.trim().is_empty();
                    v = if on { bit.to_string() } else { "0".into() };
                }
            }
            _ => {}
        }
        set(profile, group, &key, &v);
    }
    if flags.is_none() {
        // Files before FLA v10 keep only the switches.
        let on =
            |n: &str| get(profile, "PublishFlashProperties", n).is_some_and(|v| v.trim() != "0");
        let sum: u32 = AS3_SWITCHES
            .iter()
            .filter(|(n, _)| on(n))
            .map(|(_, b)| b)
            .sum();
        set(
            profile,
            "PublishFlashProperties",
            "AS3Flags",
            &sum.to_string(),
        );
    }
    x.to_bytes()
}

fn get(profile: &Element, group: &str, key: &str) -> Option<String> {
    Some(profile.child(group)?.child(key)?.text())
}

/// Sets a value legacy 5.5's new-document settings have; others are left out.
fn set(profile: &mut Element, group: &str, key: &str, value: &str) {
    let Some(e) = child_mut(profile, group).and_then(|g| child_mut(g, key)) else {
        return;
    };
    e.children = if value.is_empty() {
        Vec::new()
    } else {
        vec![Node::Text(value.to_owned())]
    };
    e.open_close = true;
}

fn child_mut<'a>(e: &'a mut Element, name: &str) -> Option<&'a mut Element> {
    e.children.iter_mut().find_map(|n| match n {
        Node::Element(c) if c.name == name => Some(c),
        _ => None,
    })
}

/// `s` escaped for XML text (the template is parsed after `{stem}` is put in).
fn xml_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props(kv: &[(&str, &str)]) -> Vec<(String, String)> {
        kv.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect()
    }

    fn value(x: &[u8], group: &str, key: &str) -> Option<String> {
        let d = xml::parse_document(x).unwrap();
        let p = d.root.child("flash_profile")?;
        get(p, group, key)
    }

    /// A FLA v9-era file (values as the corpus has them).
    #[test]
    fn cs3_settings() {
        let x = settings(
            &props(&[
                ("PublishProfileProperties::name", "Flash CS3 Settings"),
                ("Vector::Version", "8"),
                ("Vector::ActionScriptVersion", "2"),
                ("Vector::Compress Movie", "0"),
                ("Vector::Package Paths", "..\\as2\\"),
                ("Vector::AS3Strict", "1"),
                ("Vector::AS3Coach", "1"),
                ("Vector::AS3AutoDeclare", "0"),
                ("Vector::Template", "0"),
                ("Vector::Version", "9"),
                ("PublishHtmlProperties::VersionInfo", "9,0,115,0;8,0,24,0"),
                ("PublishHtmlProperties::ContentFilename", ""),
                ("PublishHtmlProperties::Width", "320"),
                ("PublishRNWKProperties::flashBitRate", "1200"),
            ]),
            "a&b",
        );
        let f = |k| value(&x, "PublishFlashProperties", k);
        let h = |k| value(&x, "PublishHtmlProperties", k);
        assert_eq!(f("Version").as_deref(), Some("8")); // the first value counts
        assert_eq!(f("ExternalPlayer").as_deref(), Some(""));
        assert_eq!(f("CompressMovie").as_deref(), Some("0"));
        assert_eq!(f("PackagePaths").as_deref(), Some("..\\as2\\"));
        assert_eq!(f("AS3Strict").as_deref(), Some("2"));
        assert_eq!(f("AS3Coach").as_deref(), Some("4"));
        assert_eq!(f("AS3AutoDeclare").as_deref(), Some("0"));
        assert_eq!(f("AS3Flags").as_deref(), Some("6"));
        assert_eq!(f("Template"), None);
        assert_eq!(h("VersionInfo").as_deref(), Some("9,0,115,0;8,0,24,0;"));
        assert_eq!(h("ContentFilename").as_deref(), Some("a&b_content.html"));
        assert_eq!(h("Width").as_deref(), Some("320"));
        assert_eq!(
            value(&x, "PublishRNWKProperties", "flashBitRate").as_deref(),
            Some("0")
        );
        let d = xml::parse_document(&x).unwrap();
        assert_eq!(
            d.root.child("flash_profile").unwrap().attr("name"),
            Some("Flash CS3 Settings")
        );
    }
}
