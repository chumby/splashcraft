//! Legacy binary FLA reader (PLAN §6): FLA v6 … FLA v10 documents, stored as an OLE2 compound
//! file (`D0 CF 11 E0`).
//!
//! The inventory: the stream table, the authoring version, and the publish settings, which
//! the `Contents` stream keeps as MFC `CString` key/value pairs. [`pic`] reads the scene and
//! symbol streams (layouts and their sources: `docs/binary-fla.md`).
//!
//! Library code takes bytes, never paths, so it builds and runs on wasm32 (PLAN §3a).

pub mod archive;
pub mod contents;
pub mod ole;
pub mod pic;
pub mod publish;
pub mod xfl;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not an OLE2 compound file")]
    NotOle,
    #[error("compound file: {0}")]
    Cfb(String),
}

/// The OLE2 signature.
pub const MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

pub fn is_ole(bytes: &[u8]) -> bool {
    bytes.starts_with(&MAGIC)
}

#[derive(Debug, Clone)]
pub struct Stream {
    /// Path inside the compound file, without the leading `/` (e.g. `Contents`, `Page 1`).
    pub name: String,
    pub size: u64,
}

/// What a binary FLA says about itself without decoding records.
#[derive(Debug, Clone, Default)]
pub struct Inventory {
    pub streams: Vec<Stream>,
    /// The `Saved by …` marker naming the saving application and its version (`… Windows 9.0
    /// build 494`; FLA v9 and later write it).
    pub saved_by: Option<String>,
    /// The version that last saved the file, as an FLA version (`"FLA v6"`, `"FLA v7"`,
    /// `"FLA v8"`, `"FLA v9"`, `"FLA v10"`), when it can be told.
    pub authoring: Option<String>,
    /// How `authoring` was found: `saved-by` or `config-path`.
    pub authoring_source: Option<&'static str>,
    /// `Contents` key/value strings such as `Vector::Version` = `8`, in file order.
    pub properties: Vec<(String, String)>,
    /// Repairs made while reading the compound file.
    pub warnings: Vec<String>,
}

impl Inventory {
    /// The first value stored under `key`.
    pub fn property(&self, key: &str) -> Option<&str> {
        self.properties
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Target SWF version from the publish settings.
    pub fn swf_version(&self) -> Option<u8> {
        self.property("Vector::Version")?.parse().ok()
    }

    /// ActionScript version (1, 2 or 3) from the publish settings.
    pub fn as_version(&self) -> Option<u8> {
        self.property("Vector::ActionScriptVersion")?.parse().ok()
    }

    pub fn stream(&self, name: &str) -> Option<&Stream> {
        self.streams.iter().find(|s| s.name == name)
    }
}

/// Opens a compound file and returns every stream's bytes, plus repair warnings.
pub fn read_streams(bytes: &[u8]) -> Result<ole::Compound, Error> {
    ole::read(bytes)
}

pub fn inventory(bytes: &[u8]) -> Result<Inventory, Error> {
    let compound = read_streams(bytes)?;
    let mut inv = Inventory {
        streams: compound
            .streams
            .iter()
            .map(|e| Stream {
                name: e.path.clone(),
                size: e.stated_size,
            })
            .collect(),
        warnings: compound.warnings.clone(),
        ..Default::default()
    };
    let Some(contents) = compound
        .streams
        .iter()
        .find(|e| e.path == "Contents")
        .map(|e| &e.data)
    else {
        return Ok(inv);
    };
    inv.saved_by = find_saved_by(contents);
    let strings = cstrings(contents);
    inv.properties = pair_properties(&strings);
    if let Some(v) = inv.saved_by.as_deref().and_then(saved_by_version) {
        inv.authoring = authoring_name(&v);
        inv.authoring_source = Some("saved-by");
    }
    if inv.authoring.is_none() {
        // FLA v8 and earlier write no marker, but their publish settings name the
        // application's configuration folder, whose name carries the version.
        if let Some(a) = strings.iter().find_map(|s| config_path_version(&s.text)) {
            inv.authoring = Some(a);
            inv.authoring_source = Some("config-path");
        }
    }
    Ok(inv)
}

fn find_saved_by(b: &[u8]) -> Option<String> {
    let needle = b"Saved by ";
    let i = b.windows(needle.len()).position(|w| w == needle)?;
    let end = b[i..]
        .iter()
        .position(|&c| !(0x20..0x7f).contains(&c))
        .map_or(b.len(), |n| i + n);
    let s = String::from_utf8_lossy(&b[i..end]).into_owned();
    // Drop the trailing "timecount = …".
    Some(s.split(" timecount").next().unwrap_or(&s).trim().to_owned())
}

fn saved_by_version(s: &str) -> Option<String> {
    s.split_whitespace()
        .find(|w| w.contains('.') && w.chars().all(|c| c.is_ascii_digit() || c == '.'))
        .map(str::to_owned)
}

/// Maps an application version (`9.0`) to the FLA version it saves (`FLA v9`).
pub fn authoring_name(version: &str) -> Option<String> {
    let major: u32 = version.split('.').next()?.parse().ok()?;
    (major >= 5).then(|| format!("FLA v{major}"))
}

fn config_path_version(s: &str) -> Option<String> {
    let i = s.find("Macromedia\\")?;
    let rest = &s[i + "Macromedia\\".len()..];
    let product = rest.split('\\').next()?;
    match product {
        // The folder names the applications used (file data, kept as written).
        p if p.starts_with("Flash 8") => Some("FLA v8".into()),
        "Flash MX 2004" => Some("FLA v7".into()),
        "Flash MX" => Some("FLA v6".into()),
        "Flash 5" => Some("FLA v5".into()),
        _ => None,
    }
}

/// An MFC `CString` found in a stream.
#[derive(Debug, Clone)]
pub struct CString {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

/// Finds every Unicode MFC `CString` (`FF FE FF`, length, UTF-16LE text) in `b`.
/// The length is a byte, or `FF` then a u16, or `FF FF` then a u32, as MFC's
/// `CArchive` writes it.
pub fn cstrings(b: &[u8]) -> Vec<CString> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 4 <= b.len() {
        if b[i] == 0xFF
            && b[i + 1] == 0xFE
            && b[i + 2] == 0xFF
            && let Some((text, end)) = read_cstring(b, i + 3)
        {
            out.push(CString {
                start: i,
                end,
                text,
            });
            i = end;
            continue;
        }
        i += 1;
    }
    out
}

fn read_cstring(b: &[u8], mut p: usize) -> Option<(String, usize)> {
    let mut len = usize::from(*b.get(p)?);
    p += 1;
    if len == 0xFF {
        len = usize::from(u16::from_le_bytes([*b.get(p)?, *b.get(p + 1)?]));
        p += 2;
        if len == 0xFFFF {
            let s = b.get(p..p + 4)?;
            len = u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize;
            p += 4;
        }
    }
    let raw = b.get(p..p + len * 2)?;
    let units: Vec<u16> = raw
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    Some((String::from_utf16_lossy(&units), p + len * 2))
}

fn is_property_key(s: &str) -> bool {
    let Some((group, name)) = s.split_once("::") else {
        return false;
    };
    !group.is_empty()
        && !name.is_empty()
        && group.chars().all(|c| c.is_ascii_alphanumeric())
        // Some have spaces: "Vector::Package Paths".
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ' ')
}

fn pair_properties(strings: &[CString]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < strings.len() {
        let (k, v) = (&strings[i], &strings[i + 1]);
        if is_property_key(&k.text) && v.start == k.end {
            out.push((k.text.clone(), v.text.clone()));
            i += 2;
        } else {
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cs(s: &str) -> Vec<u8> {
        let mut v = vec![0xFF, 0xFE, 0xFF, s.encode_utf16().count() as u8];
        for u in s.encode_utf16() {
            v.extend_from_slice(&u.to_le_bytes());
        }
        v
    }

    #[test]
    fn pairs_publish_properties() {
        let mut b = vec![1, 2, 3];
        for s in [
            "Vector::Version",
            "8",
            "Vector::ActionScriptVersion",
            "2",
            "Vector::Package Paths",
            "as2",
            "junk",
        ] {
            b.extend(cs(s));
        }
        let props = pair_properties(&cstrings(&b));
        assert_eq!(
            props,
            vec![
                ("Vector::Version".into(), "8".into()),
                ("Vector::ActionScriptVersion".into(), "2".into()),
                ("Vector::Package Paths".into(), "as2".into())
            ]
        );
    }

    #[test]
    fn version_names() {
        assert_eq!(
            saved_by_version("Saved by Adobe Flash Mac Intel 9.0 build 494").as_deref(),
            Some("9.0")
        );
        assert_eq!(authoring_name("10.0").as_deref(), Some("FLA v10"));
        assert_eq!(
            config_path_version(
                "C:\\Documents and Settings\\x\\Macromedia\\Flash 8\\en\\Configuration\\Html\\Default.html"
            ),
            Some("FLA v8".into())
        );
    }
}
