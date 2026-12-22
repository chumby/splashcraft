//! SWC loading: the zip container, `catalog.xml`, and the ABC blocks of each library SWF.

use std::io::Read;

use crate::swf::{self, DoAbc};
use crate::vfs::SourceProvider;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwcError(pub String);

impl std::fmt::Display for SwcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SwcError {}

fn err<T>(m: impl Into<String>) -> Result<T, SwcError> {
    Err(SwcError(m.into()))
}

// ---------------------------------------------------------------------------------------------
// Zip

/// A zip archive's file entries (stored or deflated; no zip64, no encryption).
#[derive(Clone, Debug)]
pub struct Zip<'a> {
    data: &'a [u8],
    pub entries: Vec<ZipEntry>,
}

#[derive(Clone, Debug)]
pub struct ZipEntry {
    pub name: String,
    method: u16,
    compressed_size: usize,
    size: usize,
    local_header: usize,
}

fn le16(d: &[u8], p: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*d.get(p)?, *d.get(p + 1)?]))
}

fn le32(d: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_le_bytes([*d.get(p)?, *d.get(p + 1)?, *d.get(p + 2)?, *d.get(p + 3)?]))
}

impl<'a> Zip<'a> {
    pub fn open(data: &'a [u8]) -> Result<Zip<'a>, SwcError> {
        // End of central directory: the last "PK\x05\x06" within the final 64 KiB + 22 bytes.
        let min = data.len().saturating_sub(22 + 0xffff);
        let eocd = (min..data.len().saturating_sub(21)).rev().find(|&p| data[p..].starts_with(b"PK\x05\x06"));
        let Some(eocd) = eocd else { return err("not a zip file") };
        let bad = || SwcError("corrupt zip directory".into());
        let count = le16(data, eocd + 10).ok_or_else(bad)? as usize;
        let mut p = le32(data, eocd + 16).ok_or_else(bad)? as usize;
        let mut entries = Vec::with_capacity(count.min(4096));
        for _ in 0..count {
            if le32(data, p) != Some(0x0201_4b50) {
                return Err(bad());
            }
            let method = le16(data, p + 10).ok_or_else(bad)?;
            let compressed_size = le32(data, p + 20).ok_or_else(bad)? as usize;
            let size = le32(data, p + 24).ok_or_else(bad)? as usize;
            let name_len = le16(data, p + 28).ok_or_else(bad)? as usize;
            let extra_len = le16(data, p + 30).ok_or_else(bad)? as usize;
            let comment_len = le16(data, p + 32).ok_or_else(bad)? as usize;
            let local_header = le32(data, p + 42).ok_or_else(bad)? as usize;
            let name = data.get(p + 46..p + 46 + name_len).ok_or_else(bad)?;
            entries.push(ZipEntry { name: String::from_utf8_lossy(name).into_owned(), method, compressed_size, size, local_header });
            p += 46 + name_len + extra_len + comment_len;
        }
        Ok(Zip { data, entries })
    }

    pub fn read(&self, name: &str) -> Result<Vec<u8>, SwcError> {
        let Some(e) = self.entries.iter().find(|e| e.name == name) else { return err(format!("{name} not found in zip")) };
        let d = self.data;
        let bad = || SwcError(format!("corrupt zip entry {name}"));
        let p = e.local_header;
        if le32(d, p) != Some(0x0403_4b50) {
            return Err(bad());
        }
        let start = p + 30 + le16(d, p + 26).ok_or_else(bad)? as usize + le16(d, p + 28).ok_or_else(bad)? as usize;
        let raw = d.get(start..start.checked_add(e.compressed_size).ok_or_else(bad)?).ok_or_else(bad)?;
        match e.method {
            0 => Ok(raw.to_vec()),
            8 => {
                let mut out = Vec::with_capacity(e.size.min(64 << 20));
                flate2::read::DeflateDecoder::new(raw).read_to_end(&mut out).map_err(|x| SwcError(format!("{name}: {x}")))?;
                Ok(out)
            }
            m => err(format!("{name}: unsupported zip compression method {m}")),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Minimal XML (elements and attributes only; enough for catalog.xml)

#[derive(Clone, Debug, Default)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Element>,
}

impl Element {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    pub fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|c| c.name == name)
    }

    pub fn children_named<'s>(&'s self, name: &'s str) -> impl Iterator<Item = &'s Element> + 's {
        self.children.iter().filter(move |c| c.name == name)
    }
}

fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(j) = rest.find(';') else { break };
        let ent = &rest[1..j];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[j + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Parse an XML document into its root element. Text, comments, processing instructions and
/// DOCTYPEs are skipped.
pub fn parse_xml(text: &str) -> Result<Element, SwcError> {
    let b = text.as_bytes();
    let mut stack: Vec<Element> = vec![Element::default()];
    let mut p = 0;
    while let Some(off) = text[p..].find('<') {
        p += off;
        let rest = &text[p..];
        if rest.starts_with("<?") {
            p += rest.find("?>").map(|i| i + 2).ok_or_else(|| SwcError("unterminated <?".into()))?;
        } else if rest.starts_with("<!--") {
            p += rest.find("-->").map(|i| i + 3).ok_or_else(|| SwcError("unterminated comment".into()))?;
        } else if rest.starts_with("<![CDATA[") {
            p += rest.find("]]>").map(|i| i + 3).ok_or_else(|| SwcError("unterminated CDATA".into()))?;
        } else if rest.starts_with("<!") {
            p += rest.find('>').map(|i| i + 1).ok_or_else(|| SwcError("unterminated <!".into()))?;
        } else if rest.starts_with("</") {
            let end = rest.find('>').ok_or_else(|| SwcError("unterminated end tag".into()))?;
            let name = rest[2..end].trim();
            let el = stack.pop().filter(|e| e.name == name).ok_or_else(|| SwcError(format!("mismatched </{name}>")))?;
            stack.last_mut().ok_or_else(|| SwcError("unbalanced XML".into()))?.children.push(el);
            p += end + 1;
        } else {
            let mut q = p + 1;
            let name_start = q;
            while q < b.len() && !b[q].is_ascii_whitespace() && b[q] != b'>' && b[q] != b'/' {
                q += 1;
            }
            let mut el = Element { name: text[name_start..q].to_string(), ..Default::default() };
            let self_closing;
            loop {
                while q < b.len() && b[q].is_ascii_whitespace() {
                    q += 1;
                }
                if q >= b.len() {
                    return err("unterminated start tag");
                }
                if b[q] == b'>' {
                    self_closing = false;
                    q += 1;
                    break;
                }
                if text[q..].starts_with("/>") {
                    self_closing = true;
                    q += 2;
                    break;
                }
                let an = q;
                while q < b.len() && b[q] != b'=' && !b[q].is_ascii_whitespace() && b[q] != b'>' {
                    q += 1;
                }
                let aname = text[an..q].to_string();
                while q < b.len() && b[q].is_ascii_whitespace() {
                    q += 1;
                }
                if q >= b.len() || b[q] != b'=' {
                    return err(format!("attribute {aname} has no value"));
                }
                q += 1;
                while q < b.len() && b[q].is_ascii_whitespace() {
                    q += 1;
                }
                let Some(&quote) = b.get(q) else { return err("unterminated attribute") };
                if quote != b'"' && quote != b'\'' {
                    return err(format!("attribute {aname} is not quoted"));
                }
                let vstart = q + 1;
                let vend = text[vstart..].find(quote as char).map(|i| vstart + i).ok_or_else(|| SwcError("unterminated attribute".into()))?;
                el.attrs.push((aname, unescape(&text[vstart..vend])));
                q = vend + 1;
            }
            p = q;
            if self_closing {
                stack.last_mut().ok_or_else(|| SwcError("unbalanced XML".into()))?.children.push(el);
            } else {
                stack.push(el);
            }
        }
    }
    if stack.len() != 1 {
        return err("unclosed element");
    }
    let mut doc = stack.pop().unwrap_or_default();
    match doc.children.len() {
        1 => Ok(doc.children.remove(0)),
        _ => err("XML document must have one root element"),
    }
}

// ---------------------------------------------------------------------------------------------
// Catalog and SWC

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatalogScript {
    pub name: String,
    pub mod_time: String,
    /// Definitions (`pkg:Name`) the script defines.
    pub defs: Vec<String>,
    /// (definition, dependency type: `i` inheritance, `n` namespace, `s` signature, `e`
    /// expression).
    pub deps: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatalogLibrary {
    pub path: String,
    pub scripts: Vec<CatalogScript>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalog {
    pub swc_version: String,
    pub flex_version: String,
    pub libraries: Vec<CatalogLibrary>,
    /// Other files listed in `<files>`: (path, mod time).
    pub files: Vec<(String, String)>,
    /// `<components>`: class names (`className`), in catalog order.
    pub components: Vec<String>,
}

pub fn parse_catalog(text: &str) -> Result<Catalog, SwcError> {
    let root = parse_xml(text)?;
    if root.name != "swc" {
        return err("catalog.xml: root element is not <swc>");
    }
    let mut c = Catalog::default();
    if let Some(v) = root.child("versions") {
        c.swc_version = v.child("swc").and_then(|e| e.attr("version")).unwrap_or("").into();
        c.flex_version = v.child("flex").and_then(|e| e.attr("version")).unwrap_or("").into();
    }
    if let Some(libs) = root.child("libraries") {
        for l in libs.children_named("library") {
            let mut lib = CatalogLibrary { path: l.attr("path").unwrap_or("").into(), scripts: Vec::new() };
            for s in l.children_named("script") {
                lib.scripts.push(CatalogScript {
                    name: s.attr("name").unwrap_or("").into(),
                    mod_time: s.attr("mod").unwrap_or("").into(),
                    defs: s.children_named("def").filter_map(|d| d.attr("id")).map(String::from).collect(),
                    deps: s
                        .children_named("dep")
                        .filter_map(|d| Some((d.attr("id")?.to_string(), d.attr("type").unwrap_or("").to_string())))
                        .collect(),
                });
            }
            c.libraries.push(lib);
        }
    }
    if let Some(comps) = root.child("components") {
        for comp in comps.children_named("component") {
            if let Some(n) = comp.attr("className") {
                c.components.push(n.to_string());
            }
        }
    }
    if let Some(files) = root.child("files") {
        for f in files.children_named("file") {
            c.files.push((f.attr("path").unwrap_or("").into(), f.attr("mod").unwrap_or("").into()));
        }
    }
    Ok(c)
}

#[derive(Clone, Debug)]
pub struct SwcLibrary {
    pub path: String,
    pub scripts: Vec<CatalogScript>,
    /// The library SWF's ABC blocks, in file order.
    pub abc: Vec<DoAbc>,
}

#[derive(Clone, Debug)]
pub struct Swc {
    pub catalog: Catalog,
    pub libraries: Vec<SwcLibrary>,
}

/// Read a SWC from its bytes.
pub fn read_swc(data: &[u8]) -> Result<Swc, SwcError> {
    let zip = Zip::open(data)?;
    let cat = zip.read("catalog.xml")?;
    let catalog = parse_catalog(&String::from_utf8_lossy(&cat))?;
    let mut libraries = Vec::new();
    for lib in &catalog.libraries {
        let bytes = zip.read(&lib.path)?;
        let swf = swf::parse(&bytes).map_err(|e| SwcError(format!("{}: {e}", lib.path)))?;
        libraries.push(SwcLibrary { path: lib.path.clone(), scripts: lib.scripts.clone(), abc: swf.abc_blocks() });
    }
    Ok(Swc { catalog, libraries })
}

/// Read a SWC through a source provider.
pub fn load_swc(fs: &dyn SourceProvider, path: &str) -> Result<Swc, SwcError> {
    let Some(data) = fs.read(path) else { return err(format!("{path}: cannot read file")) };
    read_swc(&data).map_err(|e| SwcError(format!("{path}: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog() {
        let x = r#"<?xml version="1.0" encoding ="utf-8"?>
<swc xmlns="http://www.adobe.com/flash/swccatalog/9">
  <versions><swc version="1.2" /><flex version="4.0.0" build="0" /></versions>
  <!-- c -->
  <libraries>
    <library path="library.swf">
      <script name="a/B" mod="12">
        <def id="a:B" />
        <dep id="Object" type="i" />
        <dep id="a:C&amp;D" type="e" />
      </script>
    </library>
  </libraries>
  <files><file path="x.png" mod="3" /></files>
</swc>"#;
        let c = parse_catalog(x).unwrap();
        assert_eq!(c.swc_version, "1.2");
        let s = &c.libraries[0].scripts[0];
        assert_eq!(s.defs, vec!["a:B"]);
        assert_eq!(s.deps[1], ("a:C&D".to_string(), "e".to_string()));
        assert_eq!(c.files, vec![("x.png".to_string(), "3".to_string())]);
    }
}
