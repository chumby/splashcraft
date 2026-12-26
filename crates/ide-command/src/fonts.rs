//! Font symbols (Text ▸ Font Embedding), as legacy 5.5 makes them.
//!
//! What legacy 5.5 does:
//! - The dialog's + adds "Font N" (the next free number) with the settings of the font
//!   selected in it; OK with no fonts in the list adds nothing.
//! - Each font is a `DOMFontItem` in `DOMDocument.xml`'s `<fonts>`, the newest first:
//!   `name`, `itemID`, linkage, `font` (the face's PostScript name, so the style is in
//!   the face), `size="0"`, `id` (one past the highest), `sourceLastImported` (the time),
//!   `embeddedCharacters`, `embedRanges` (the ticked ranges' ids, `|`-separated).
//! - Export for ActionScript (ActionScript tab) fills in the class (the name without
//!   spaces) and `flash.text.Font` as its base class, and writes `linkageExportForAS`,
//!   `linkageBaseClass`, `linkageClassName`, no identifier, and Export in Frame 1 only when
//!   it is off.
//!
//! The character ranges are legacy 5.5's own, read from its `FontEmbedding/UnicodeTable.xml`
//! (`parse_ranges`) where the user has it, else our own table ([`crate::char_ranges`]).

use crate::{Command, Error};
use ide_model::xmlmap::Meta;
use ide_model::{Document, Item, LibItem, List};

/// A character range of the Font Embedding dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Range {
    /// Its number in `embedRanges`.
    pub id: u32,
    pub name: String,
    /// Inclusive code point spans.
    pub spans: Vec<(u32, u32)>,
}

impl Range {
    /// How many characters the range has.
    pub fn len(&self) -> usize {
        self.spans.iter().map(|(a, b)| (b - a + 1) as usize).sum()
    }
    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }
    pub fn contains(&self, c: u32) -> bool {
        self.spans.iter().any(|&(a, b)| (a..=b).contains(&c))
    }
    /// Its characters.
    pub fn chars(&self) -> impl Iterator<Item = char> + '_ {
        self.spans
            .iter()
            .flat_map(|&(a, b)| a..=b)
            .filter_map(char::from_u32)
    }
}

/// The dialog's ranges, in its order ("All" first), from a `UnicodeTable.xml` like legacy 5.5's
/// (`<glyphRange name id>` holding `<range min="0x…" max="0x…"/>`).
pub fn parse_ranges(xml: &[u8]) -> Result<Vec<Range>, String> {
    let root = ide_xfl::xml::parse(xml)?;
    let hex = |s: &str| u32::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok();
    let elements = |e: &ide_xfl::xml::Element| -> Vec<ide_xfl::xml::Element> {
        e.children
            .iter()
            .filter_map(|n| match n {
                ide_xfl::xml::Node::Element(c) => Some(c.clone()),
                _ => None,
            })
            .collect()
    };
    Ok(elements(&root)
        .iter()
        .filter(|g| g.name == "glyphRange")
        .filter_map(|g| {
            let spans = elements(g)
                .iter()
                .filter(|r| r.name == "range")
                .filter_map(|r| Some((hex(r.attr("min")?)?, hex(r.attr("max")?)?)))
                .collect();
            Some(Range {
                id: g.attr("id")?.trim().parse().ok()?,
                name: g.attr("name")?.trim().to_owned(),
                spans,
            })
        })
        .collect())
}

/// The dialog's "Estimated glyphs": the characters of the ticked ranges and the extra
/// characters, each once, that the font has (`has`).
pub fn estimated_glyphs(
    ranges: &[Range],
    ids: &[u32],
    extra: &str,
    has: &dyn Fn(char) -> bool,
) -> usize {
    let mut set = std::collections::BTreeSet::new();
    for r in ranges.iter().filter(|r| ids.contains(&r.id)) {
        set.extend(r.chars().filter(|&c| has(c)));
    }
    set.extend(extra.chars().filter(|&c| !c.is_control() && has(c)));
    set.len()
}

/// A font symbol's linkage (the dialog's ActionScript tab).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontLinkage {
    pub export_for_as: bool,
    pub export_in_first_frame: bool,
    pub class_name: String,
    pub base_class: String,
    pub export_for_rs: bool,
    pub import_for_rs: bool,
    pub url: String,
}

/// A font symbol as the Font Embedding dialog edits it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontSymbol {
    /// The library name it had (`None` for a font added in the dialog).
    pub original: Option<String>,
    pub name: String,
    /// The face's PostScript name (`font`).
    pub face: String,
    /// Ticked ranges, in the order they were ticked (`embedRanges`).
    pub ranges: Vec<u32>,
    /// Also include these characters (`embeddedCharacters`).
    pub chars: String,
    pub linkage: FontLinkage,
}

impl FontSymbol {
    /// The settings of a `DOMFontItem`.
    pub fn of(item: &LibItem) -> Self {
        let name = item.name.clone().unwrap_or_default();
        Self {
            original: Some(name.clone()),
            name,
            face: item.font.clone().unwrap_or_default(),
            ranges: item
                .embed_ranges
                .as_deref()
                .unwrap_or("")
                .split('|')
                .filter_map(|s| s.trim().parse().ok())
                .collect(),
            chars: item.embedded_characters.clone().unwrap_or_default(),
            linkage: FontLinkage {
                export_for_as: item.linkage_export_for_as == Some(true),
                export_in_first_frame: item.linkage_export_in_first_frame != Some(false),
                class_name: item.linkage_class_name.clone().unwrap_or_default(),
                base_class: item.linkage_base_class.clone().unwrap_or_default(),
                export_for_rs: item.linkage_export_for_rs == Some(true),
                import_for_rs: item.linkage_import_for_rs == Some(true),
                url: item.linkage_url.clone().unwrap_or_default(),
            },
        }
    }

    /// Ticks Export for ActionScript as legacy 5.5 does: in frame 1, the name without spaces as the
    /// class, `flash.text.Font` as the base class (each only if empty).
    pub fn export(&mut self) {
        let l = &mut self.linkage;
        l.export_for_as = true;
        l.export_in_first_frame = true;
        if l.class_name.is_empty() {
            l.class_name = self.name.split_whitespace().collect();
        }
        if l.base_class.is_empty() {
            l.base_class = "flash.text.Font".into();
        }
    }

    /// Writes these settings onto an item.
    fn apply(&self, it: &mut LibItem) {
        let some = |s: &str| (!s.is_empty()).then(|| s.to_owned());
        it.name = Some(self.name.clone());
        it.font = Some(self.face.clone());
        it.embed_ranges = some(
            &self
                .ranges
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join("|"),
        );
        it.embedded_characters = some(&self.chars);
        let l = &self.linkage;
        let exp = l.export_for_as;
        it.linkage_export_for_as = exp.then_some(true);
        it.linkage_export_in_first_frame = (exp && !l.export_in_first_frame).then_some(false);
        it.linkage_class_name = some(&l.class_name).filter(|_| exp);
        it.linkage_base_class = some(&l.base_class).filter(|_| exp);
        it.linkage_export_for_rs = l.export_for_rs.then_some(true);
        it.linkage_import_for_rs = l.import_for_rs.then_some(true);
        it.linkage_url = some(&l.url).filter(|_| l.export_for_rs || l.import_for_rs);
    }
}

/// The font symbols, newest first (as `<fonts>` lists them).
pub fn list(doc: &Document) -> Vec<&LibItem> {
    doc.dom.fonts.iter().flat_map(List::iter).collect()
}

/// The font symbol named `name`.
pub fn find<'a>(doc: &'a Document, name: &str) -> Option<&'a LibItem> {
    list(doc)
        .into_iter()
        .find(|f| f.name.as_deref() == Some(name))
}

/// "Font N" for the next font the dialog adds: the lowest N that neither the library nor
/// `taken` (the dialog's own fonts) uses.
pub fn next_name(doc: &Document, taken: &[&str]) -> String {
    (1..)
        .map(|k| format!("Font {k}"))
        .find(|n| !crate::symbol::name_taken(doc, n) && !taken.contains(&n.as_str()))
        .unwrap_or_default()
}

/// The order legacy 5.5 writes a new font item's attributes in.
const ORDER: &[&str] = &[
    "name",
    "itemID",
    "linkageExportForAS",
    "linkageExportInFirstFrame",
    "linkageBaseClass",
    "linkageClassName",
    "linkageExportForRS",
    "linkageImportForRS",
    "linkageURL",
    "font",
    "bitmap",
    "size",
    "id",
    "sourceLastImported",
    "includeFontVariants",
    "isDefineFont4",
    "embeddedCharacters",
    "embedRanges",
    "bitmapSize",
];

/// `library.addNewItem("font", name)` as legacy 5.5 makes it: Times (`Times-Roman`), size 12 (no
/// `size`), `bitmapSize="240"`, the newest first. Returns the command and the name it got.
pub fn new_item(doc: &Document, name: Option<&str>, now: u64) -> Result<(Command, String), Error> {
    let name = match name {
        Some(n) => {
            let (folder, leaf) = n.rsplit_once('/').unwrap_or(("", n));
            if leaf.trim().is_empty() {
                return Err(Error::BadName);
            }
            if !folder.is_empty() && !crate::library::is_folder(doc, folder) {
                return Err(Error::NoFolder);
            }
            if crate::symbol::name_taken(doc, n) {
                return Err(Error::NameTaken);
            }
            n.to_owned()
        }
        None => next_name(doc, &[]),
    };
    let id = list(doc).iter().filter_map(|f| f.id).max().unwrap_or(0) + 1;
    let it = LibItem {
        kind: "DOMFontItem".into(),
        meta: Meta::with_attr_order(ORDER),
        name: Some(name.clone()),
        item_id: Some(crate::symbol::item_id(doc, now)),
        font: Some("Times-Roman".into()),
        id: Some(id),
        source_last_imported: Some(now),
        bitmap_size: Some(240.0),
        ..Default::default()
    };
    let mut l = doc.dom.fonts.clone().unwrap_or_else(|| List::new("fonts"));
    l.items.insert(0, Item::Typed(it));
    Ok((Command::SetFonts(Some(l)), name))
}

/// The font symbol `name` changed by `f` (fontItem properties set by a script).
pub fn set_item(
    doc: &Document,
    name: &str,
    f: impl FnOnce(&mut LibItem),
) -> Result<Command, Error> {
    let mut l = doc.dom.fonts.clone().ok_or(Error::NoSymbol)?;
    let it = l
        .items
        .iter_mut()
        .find_map(|i| match i {
            Item::Typed(t) if t.name.as_deref() == Some(name) => Some(t),
            _ => None,
        })
        .ok_or(Error::NoSymbol)?;
    f(it);
    Ok(Command::SetFonts(Some(l)))
}

/// Font Embedding ▸ OK: the library's font symbols become `fonts` (the dialog's list, in
/// the order they were added). Fonts no longer listed are deleted, changed ones keep
/// their `itemID` and `id`, new ones go first.
pub fn set_fonts(doc: &Document, fonts: &[FontSymbol], now: u64) -> Result<Command, Error> {
    for (i, f) in fonts.iter().enumerate() {
        let n = f.name.trim();
        if n.is_empty() || n.contains('/') || f.face.is_empty() {
            return Err(Error::BadName);
        }
        if fonts[..i].iter().any(|g| g.name == f.name)
            || (f.original.as_deref() != Some(f.name.as_str())
                && crate::symbol::name_taken(doc, &f.name)
                && !fonts
                    .iter()
                    .any(|g| g.original.as_deref() == Some(f.name.as_str())))
        {
            return Err(Error::NameTaken);
        }
    }
    let mut items: Vec<Item<LibItem>> = Vec::new();
    // Kept and changed fonts stay where they are.
    for it in doc.dom.fonts.iter().flat_map(|l| l.items.iter()) {
        match it {
            Item::Typed(old) => {
                let Some(f) = fonts
                    .iter()
                    .find(|f| f.original.is_some() && f.original == old.name)
                else {
                    continue;
                };
                let mut new = old.clone();
                f.apply(&mut new);
                items.push(Item::Typed(new));
            }
            other => items.push(other.clone()),
        }
    }
    let mut doc2 = doc.clone();
    let mut id = list(doc).iter().filter_map(|f| f.id).max().unwrap_or(0);
    let mut added = Vec::new();
    for f in fonts.iter().filter(|f| f.original.is_none()) {
        id += 1;
        let mut it = LibItem {
            kind: "DOMFontItem".into(),
            meta: Meta::with_attr_order(ORDER),
            item_id: Some(crate::symbol::item_id(&doc2, now)),
            size: Some(0.0),
            id: Some(id),
            source_last_imported: Some(now),
            ..Default::default()
        };
        f.apply(&mut it);
        // Later item IDs count past this one.
        doc2.dom
            .fonts
            .get_or_insert_with(|| List::new("fonts"))
            .items
            .push(Item::Typed(it.clone()));
        added.push(Item::Typed(it));
    }
    added.reverse();
    added.extend(items);
    let new = if added.is_empty() {
        None
    } else {
        let mut l = doc.dom.fonts.clone().unwrap_or_else(|| List::new("fonts"));
        l.items = added;
        Some(l)
    };
    Ok(Command::SetFonts(new))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_table() {
        let xml = br#"<fontEmbeddingTable>
<glyphRange name="Numerals [0..9] " id="3" >
	<range min="0x002E" max="0x002E" />
	<range min="0x0030" max="0x0039" />
</glyphRange>
</fontEmbeddingTable>"#;
        let r = parse_ranges(xml).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(
            (r[0].id, r[0].name.as_str(), r[0].len()),
            (3, "Numerals [0..9]", 11)
        );
        assert_eq!(estimated_glyphs(&r, &[3], "1x", &|_| true), 12);
    }

    /// The probe: Font 1 (Times Regular, Uppercase + Numerals, "xyzA", exported), then Font 2
    /// (Times Bold, Numerals, "xyzA"), as legacy 5.5 saved them.
    #[test]
    fn new_fonts_as_legacy_writes_them() {
        let mut doc = Document::default();
        let mut f1 = FontSymbol {
            name: next_name(&doc, &[]),
            face: "Times-Roman".into(),
            ranges: vec![1, 3],
            chars: "xyzA".into(),
            ..Default::default()
        };
        f1.export();
        let f2 = FontSymbol {
            name: next_name(&doc, &["Font 1"]),
            face: "Times-Bold".into(),
            ranges: vec![3],
            chars: "xyzA".into(),
            ..Default::default()
        };
        let now = 0x6af3c105;
        let c = set_fonts(&doc, &[f1, f2], now).unwrap();
        crate::apply(&mut doc, &c).unwrap();
        let xml: Vec<String> = list(&doc)
            .iter()
            .map(|f| {
                use ide_model::node::XmlNode;
                let e = f.to_xml();
                let a: Vec<String> = e
                    .attrs
                    .iter()
                    .map(|(k, v)| format!("{k}=\"{v}\""))
                    .collect();
                format!("<{} {}/>", e.name, a.join(" "))
            })
            .collect();
        assert_eq!(
            xml,
            [
                r#"<DOMFontItem name="Font 2" itemID="6af3c105-00000002" font="Times-Bold" size="0" id="2" sourceLastImported="1794359557" embeddedCharacters="xyzA" embedRanges="3"/>"#,
                r#"<DOMFontItem name="Font 1" itemID="6af3c105-00000001" linkageExportForAS="true" linkageBaseClass="flash.text.Font" linkageClassName="Font1" font="Times-Roman" size="0" id="1" sourceLastImported="1794359557" embeddedCharacters="xyzA" embedRanges="1|3"/>"#,
            ]
        );
        // Editing keeps the items' ids; a font left out is deleted.
        let mut fs: Vec<FontSymbol> = list(&doc).iter().map(|f| FontSymbol::of(f)).collect();
        fs[1].chars = "q".into();
        fs.remove(0);
        let c = set_fonts(&doc, &fs, now + 5).unwrap();
        crate::apply(&mut doc, &c).unwrap();
        let l = list(&doc);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].item_id.as_deref(), Some("6af3c105-00000001"));
        assert_eq!(l[0].embedded_characters.as_deref(), Some("q"));
        // Names must be free.
        let mut dup = FontSymbol::of(l[0]);
        dup.original = None;
        assert_eq!(
            set_fonts(&doc, &[FontSymbol::of(l[0]), dup], now),
            Err(Error::NameTaken)
        );
    }
}

#[cfg(test)]
mod save_tests {
    use super::*;

    /// `<fonts>` comes first in a document that had none (legacy 5.5 writes it before
    /// `<timelines>`).
    #[test]
    fn fonts_list_goes_before_timelines() {
        let mut doc = Document::new_blank("x");
        let f = FontSymbol {
            name: "Font 1".into(),
            face: "Times-Roman".into(),
            ..Default::default()
        };
        let c = set_fonts(&doc, &[f], 1).unwrap();
        crate::apply(&mut doc, &c).unwrap();
        let files = doc.save();
        let xml = String::from_utf8_lossy(files.get("DOMDocument.xml").unwrap()).into_owned();
        let (a, b) = (
            xml.find("<fonts>").unwrap(),
            xml.find("<timelines>").unwrap(),
        );
        assert!(a < b, "{xml}");
    }
}
