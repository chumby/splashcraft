//! The Strings panel (Window ▸ Other Panels ▸ Strings), as legacy 5.5 keeps its data (st1–st3):
//!
//! - the settings on `DOMDocument`: `hasLanguagePanelData`, `languageAvailableIndex` (the
//!   number of languages), `languageAvailableList` ("de (German),en (English)", sorted),
//!   `languageURL`, `languageDefault` (the default runtime language), `languageForStage`
//!   (its code), `languageAutoDetect="false"` and `languageStringReplaceMethod` (`stage`:
//!   manually using the stage language; `custom`: via ActionScript; left out: automatically
//!   at runtime);
//! - a dynamic or input text field's ID: its `localizationStringID`;
//! - the strings themselves in XLIFF files beside the document, one a language:
//!   `<lang>/<document>_<lang>.xml`, written when the document is saved.
//!
//! Choosing the stage language puts that language's strings into the fields with IDs.

use ide_model::{Document, Item, PageElement, TimelineRef};

use crate::{Command, ElementPath, Error};

/// The languages the Settings dialog lists (legacy 5.5's `IDS_STRINGS_PANEL_SETTINGS_LANGLIST`).
pub const LANGUAGES: &[&str] = &[
    "cs (Czech)",
    "da (Danish)",
    "de (German)",
    "en (English)",
    "es (Spanish)",
    "fi (Finnish)",
    "fr (French)",
    "hu (Hungarian)",
    "it (Italian)",
    "ja (Japanese)",
    "ko (Korean)",
    "no (Norwegian)",
    "nl (Dutch)",
    "pl (Polish)",
    "pt (Portuguese)",
    "ru (Russian)",
    "sv (Swedish)",
    "tr (Turkish)",
    "xu (Other/unknown)",
    "zh-CN (Chinese Simplified)",
    "zh-TW (Chinese Traditional)",
];

/// Settings ▸ Replace strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Replace {
    /// Automatically at runtime.
    #[default]
    Auto,
    /// Manually using the stage language.
    Stage,
    /// Via ActionScript at runtime.
    Custom,
}

/// The panel's settings.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Settings {
    /// Active languages, as listed ("en (English)"), sorted.
    pub languages: Vec<String>,
    /// The default runtime language (one of `languages`).
    pub default: Option<String>,
    /// The stage language's code ("en").
    pub stage: Option<String>,
    pub replace: Replace,
    pub url: String,
}

/// A language's code: "en (English)" → "en"; a custom one as it is.
pub fn code(label: &str) -> &str {
    label.split(" (").next().unwrap_or(label).trim()
}

impl Settings {
    /// The document's settings.
    pub fn of(doc: &Document) -> Self {
        let d = &doc.dom;
        Self {
            languages: d
                .language_available_list
                .as_deref()
                .unwrap_or_default()
                .split(',')
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect(),
            default: d.language_default.clone(),
            stage: d.language_for_stage.clone(),
            replace: match d.language_string_replace_method.as_deref() {
                Some("stage") => Replace::Stage,
                Some("custom") => Replace::Custom,
                _ => Replace::Auto,
            },
            url: d.language_url.clone().unwrap_or_default(),
        }
    }

    /// The active languages' codes.
    pub fn codes(&self) -> Vec<String> {
        self.languages.iter().map(|l| code(l).to_owned()).collect()
    }
}

/// The document's languages as the file keeps them (`hasLanguagePanelData`, `language…`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Languages {
    has_language_panel_data: Option<bool>,
    language_available_index: Option<u32>,
    language_available_list: Option<String>,
    language_url: Option<String>,
    language_default: Option<String>,
    language_for_stage: Option<String>,
    language_auto_detect: Option<bool>,
    language_string_replace_method: Option<String>,
}

impl Languages {
    fn of(d: &ide_model::DomDocument) -> Self {
        Self {
            has_language_panel_data: d.has_language_panel_data,
            language_available_index: d.language_available_index,
            language_available_list: d.language_available_list.clone(),
            language_url: d.language_url.clone(),
            language_default: d.language_default.clone(),
            language_for_stage: d.language_for_stage.clone(),
            language_auto_detect: d.language_auto_detect,
            language_string_replace_method: d.language_string_replace_method.clone(),
        }
    }

    /// Puts them into the document; returns those it had.
    pub(crate) fn put(self, d: &mut ide_model::DomDocument) -> Self {
        let old = Self::of(d);
        d.has_language_panel_data = self.has_language_panel_data;
        d.language_available_index = self.language_available_index;
        d.language_available_list = self.language_available_list;
        d.language_url = self.language_url;
        d.language_default = self.language_default;
        d.language_for_stage = self.language_for_stage;
        d.language_auto_detect = self.language_auto_detect;
        d.language_string_replace_method = self.language_string_replace_method;
        old
    }
}

/// The document given `s` as its settings, as legacy 5.5 writes them (one History step).
pub fn set_settings(s: &Settings) -> Command {
    let mut d = Languages::default();
    let mut langs = s.languages.clone();
    langs.sort();
    langs.dedup();
    let any = !langs.is_empty();
    d.has_language_panel_data = any.then_some(true);
    d.language_available_index = any.then_some(langs.len() as u32);
    d.language_available_list = any.then(|| langs.join(","));
    d.language_url =
        (any && s.replace != Replace::Stage && !s.url.is_empty()).then(|| s.url.clone());
    // The default runtime language: the one chosen, else (manual replacing) the first.
    d.language_default = s
        .default
        .clone()
        .filter(|l| langs.contains(l))
        .or_else(|| langs.first().cloned())
        .filter(|_| any);
    d.language_for_stage = s
        .stage
        .clone()
        .filter(|c| langs.iter().any(|l| code(l) == c))
        .or_else(|| d.language_default.as_deref().map(|l| code(l).to_owned()))
        .filter(|_| any);
    d.language_auto_detect = (any && s.replace == Replace::Stage).then_some(false);
    d.language_string_replace_method = match s.replace {
        _ if !any => None,
        Replace::Auto => None,
        Replace::Stage => Some("stage".into()),
        Replace::Custom => Some("custom".into()),
    };
    Command::SetLanguages(Box::new(d))
}

/// The string table: IDs in alphabetical order (as legacy 5.5 lists and saves them), each one's
/// string by language code.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Table {
    pub rows: Vec<(String, std::collections::BTreeMap<String, String>)>,
}

impl Table {
    pub fn get(&self, id: &str, lang: &str) -> Option<&str> {
        self.rows
            .iter()
            .find(|r| r.0 == id)
            .and_then(|r| r.1.get(lang))
            .map(String::as_str)
    }

    /// Sets `id`'s string in `lang` (a new row in its place for a new ID).
    pub fn set(&mut self, id: &str, lang: &str, text: &str) {
        match self.rows.iter_mut().find(|r| r.0 == id) {
            Some(r) => {
                r.1.insert(lang.to_owned(), text.to_owned());
            }
            None => {
                let mut m = std::collections::BTreeMap::new();
                m.insert(lang.to_owned(), text.to_owned());
                let at = self.rows.partition_point(|r| r.0.as_str() < id);
                self.rows.insert(at, (id.to_owned(), m));
            }
        }
    }

    /// Renames `id` to `to`, unless another row has that ID.
    pub fn rename(&mut self, id: &str, to: &str) -> bool {
        if self.has(to) {
            return false;
        }
        let Some(i) = self.rows.iter().position(|r| r.0 == id) else {
            return false;
        };
        let (_, m) = self.rows.remove(i);
        let at = self.rows.partition_point(|r| r.0.as_str() < to);
        self.rows.insert(at, (to.to_owned(), m));
        true
    }

    pub fn remove(&mut self, id: &str) {
        self.rows.retain(|r| r.0 != id);
    }

    pub fn has(&self, id: &str) -> bool {
        self.rows.iter().any(|r| r.0 == id)
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The XLIFF file for `lang` as legacy 5.5 writes it (CRLF, two-space indents, units numbered
/// `001`…), `original` the document's file name; the source language is the default runtime
/// language's code in capitals.
pub fn xliff(table: &Table, lang: &str, original: &str, source: &str) -> String {
    let mut units = String::new();
    for (i, (id, m)) in table.rows.iter().enumerate() {
        units.push_str(&format!(
            "      <trans-unit id=\"{:03}\" resname=\"{}\">\r\n        <source>{}</source>\r\n      </trans-unit>\r\n",
            i + 1,
            esc(id),
            esc(m.get(lang).map_or("", String::as_str))
        ));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\r\n<xliff version=\"1.0\" xml:lang=\"{lang}\">\r\n\r\n  <file datatype=\"plaintext\" original=\"{}\" source-language=\"{}\">\r\n    <header></header>\r\n    <body>\r\n{units}    </body>\r\n  </file>\r\n\r\n</xliff>",
        esc(original),
        source.to_uppercase()
    )
}

/// Reads an XLIFF file (as legacy 5.5 writes it, or Import XML…'s): its language and the strings by
/// ID (`resname`, else `id`), in order.
pub fn parse_xliff(bytes: &[u8]) -> Option<(String, Vec<(String, String)>)> {
    let root = ide_xfl::xml::parse(bytes).ok()?;
    let attr = |e: &ide_xfl::xml::Element, k: &str| {
        e.attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone())
    };
    let lang = attr(&root, "xml:lang").unwrap_or_default();
    let mut out = Vec::new();
    fn walk(e: &ide_xfl::xml::Element, f: &mut dyn FnMut(&ide_xfl::xml::Element)) {
        f(e);
        for c in &e.children {
            if let ide_xfl::xml::Node::Element(c) = c {
                walk(c, f);
            }
        }
    }
    walk(&root, &mut |e| {
        if e.name == "trans-unit" {
            let id = attr(e, "resname")
                .or_else(|| attr(e, "id"))
                .unwrap_or_default();
            let mut text = String::new();
            for c in &e.children {
                if let ide_xfl::xml::Node::Element(s) = c
                    && (s.name == "source" || s.name == "target")
                {
                    text = s
                        .children
                        .iter()
                        .filter_map(|n| match n {
                            ide_xfl::xml::Node::Text(t) | ide_xfl::xml::Node::CData(t) => {
                                Some(t.as_str())
                            }
                            _ => None,
                        })
                        .collect();
                    if s.name == "target" {
                        break;
                    }
                }
            }
            out.push((id, text));
        }
    });
    Some((lang, out))
}

/// The text fields with IDs: their paths and IDs (scenes, then symbols).
pub fn id_fields(doc: &Document) -> Vec<(ElementPath, String)> {
    let mut tls: Vec<TimelineRef> = (0..doc.dom.timelines.as_ref().map_or(0, |l| l.items.len()))
        .map(TimelineRef::Scene)
        .collect();
    tls.extend(
        doc.symbols
            .values()
            .filter_map(|f| f.item.name.clone())
            .map(TimelineRef::Symbol),
    );
    let mut out = Vec::new();
    for t in tls {
        let Some(tl) = doc.timeline(&t) else { continue };
        for (li, l) in tl.layers.iter().flat_map(|l| l.iter()).enumerate() {
            for (ki, f) in l.frames.iter().flat_map(|f| f.iter()).enumerate() {
                for (ei, e) in f.elements.iter().flat_map(|e| e.items.iter()).enumerate() {
                    if let Item::Typed(PageElement::Text(x)) = e
                        && let Some(id) = &x.localization_string_id
                    {
                        out.push((
                            ElementPath {
                                timeline: t.clone(),
                                layer: li,
                                keyframe: ki,
                                element: vec![ei],
                            },
                            id.clone(),
                        ));
                    }
                }
            }
        }
    }
    out
}

/// The field at `path` with ID `id` and its text `text` (the first character's attributes
/// kept), as Apply does; `id` empty takes the ID away.
pub fn apply(doc: &Document, path: &ElementPath, id: &str, text: &str) -> Result<Command, Error> {
    let Some(PageElement::Text(t)) = crate::element(doc, path) else {
        return Err(Error::NoElement);
    };
    let n = crate::text::chars(t).len();
    let mut t = crate::text::replace(t, 0, n, text);
    t.localization_string_id = (!id.is_empty()).then(|| id.to_owned());
    Ok(Command::Replace {
        path: path.clone(),
        element: Box::new(PageElement::Text(t)),
    })
}

/// Every field with ID `id` given the text `text` and, with `to`, that ID instead; `also` is
/// a field that gets them too, whatever ID it has. `None`: there is none.
pub fn set_fields(
    doc: &Document,
    id: &str,
    to: Option<&str>,
    text: Option<&str>,
    also: Option<&ElementPath>,
) -> Option<Command> {
    let mut paths: Vec<ElementPath> = also.cloned().into_iter().collect();
    for (p, i) in id_fields(doc) {
        if i == id && !paths.contains(&p) {
            paths.push(p);
        }
    }
    let mut cmds: Vec<Command> = paths
        .iter()
        .filter_map(|p| {
            let now = match text {
                Some(t) => t.to_owned(),
                None => match crate::element(doc, p) {
                    Some(PageElement::Text(t)) => {
                        crate::text::chars(t).iter().map(|c| c.0).collect()
                    }
                    _ => return None,
                },
            };
            apply(doc, p, to.unwrap_or(id), &now).ok()
        })
        .collect();
    match cmds.len() {
        0 => None,
        1 => cmds.pop(),
        _ => Some(Command::Batch(cmds)),
    }
}

/// Stage language `lang`: each field with an ID shows that language's string (an empty one
/// when the table has none), and the setting changes; one step.
pub fn set_stage_language(doc: &Document, table: &Table, lang: &str) -> Command {
    let mut cmds: Vec<Command> = id_fields(doc)
        .iter()
        .filter_map(|(p, id)| apply(doc, p, id, table.get(id, lang).unwrap_or_default()).ok())
        .collect();
    let mut l = Languages::of(&doc.dom);
    l.language_for_stage = Some(lang.to_owned());
    cmds.push(Command::SetLanguages(Box::new(l)));
    Command::Batch(cmds)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The settings as legacy 5.5 wrote them (st1: de and en, automatic; st2: en, via ActionScript
    /// with a URL; st3: en, manual).
    #[test]
    fn settings_as_legacy() {
        let attrs = |s: &Settings| {
            let mut d = Document::new_blank("t");
            crate::apply(&mut d, &set_settings(s)).unwrap();
            let x = String::from_utf8(d.save().get("DOMDocument.xml").unwrap().to_vec()).unwrap();
            let head = &x[..x.find('>').unwrap()];
            // Each `name="value"` (values have spaces).
            let mut out = Vec::new();
            let mut rest = head;
            while let Some(q) = rest.find("=\"") {
                let name = rest[..q].rsplit(' ').next().unwrap_or_default();
                let end = rest[q + 2..].find('"').unwrap() + q + 3;
                if name.starts_with("language") || name.starts_with("hasLanguage") {
                    out.push(format!("{name}{}", &rest[q..end]));
                }
                rest = &rest[end..];
            }
            out.join(" ")
        };
        let st1 = Settings {
            languages: vec!["en (English)".into(), "de (German)".into()],
            default: Some("en (English)".into()),
            stage: Some("en".into()),
            ..Default::default()
        };
        assert_eq!(
            attrs(&st1),
            r#"hasLanguagePanelData="true" languageAvailableIndex="2" languageAvailableList="de (German),en (English)" languageDefault="en (English)" languageForStage="en""#
        );
        let st2 = Settings {
            languages: vec!["en (English)".into()],
            default: Some("en (English)".into()),
            replace: Replace::Custom,
            url: "http://example.com/strings/".into(),
            ..Default::default()
        };
        assert_eq!(
            attrs(&st2),
            r#"hasLanguagePanelData="true" languageAvailableIndex="1" languageAvailableList="en (English)" languageURL="http://example.com/strings/" languageDefault="en (English)" languageForStage="en" languageStringReplaceMethod="custom""#
        );
        let st3 = Settings {
            languages: vec!["en (English)".into()],
            replace: Replace::Stage,
            ..Default::default()
        };
        assert_eq!(
            attrs(&st3),
            r#"hasLanguagePanelData="true" languageAvailableIndex="1" languageAvailableList="en (English)" languageDefault="en (English)" languageForStage="en" languageAutoDetect="false" languageStringReplaceMethod="stage""#
        );
    }

    #[test]
    fn codes() {
        assert_eq!(code("en (English)"), "en");
        assert_eq!(code("zh-CN (Chinese Simplified)"), "zh-CN");
        assert_eq!(code("x-pirate"), "x-pirate");
    }
}

/// Runtime string replacement in a published movie (the Strings panel's "automatically at runtime"
/// or "via ActionScript at runtime"), as legacy 5.5 generates it.
#[derive(Debug, Clone, PartialEq)]
pub struct Runtime {
    /// The FLA's name without `.fla` (the language files are `<lang>/<fla>_<lang>.xml`).
    pub fla: String,
    pub default: String,
    /// Automatic: the movie loads the language itself; otherwise its own code does.
    pub automatic: bool,
    /// Each language's files in the order they're tried: with a URL, the URL's first.
    pub paths: Vec<(String, String)>,
}

impl Runtime {
    /// The document's, unless it has no languages or replaces strings on the stage.
    pub fn of(doc: &Document, fla: &str) -> Option<Self> {
        let s = Settings::of(doc);
        let codes = s.codes();
        if codes.is_empty() || s.replace == Replace::Stage {
            return None;
        }
        let mut paths = Vec::new();
        for c in &codes {
            let file = format!("{c}/{fla}_{c}.xml");
            if !s.url.is_empty() {
                paths.push((c.clone(), format!("{}{file}", s.url)));
            }
            paths.push((c.clone(), file));
        }
        Some(Self {
            fla: fla.to_owned(),
            default: s
                .default
                .as_deref()
                .map_or_else(|| codes[0].clone(), |d| code(d).to_owned()),
            automatic: s.replace == Replace::Auto,
            paths,
        })
    }

    /// ActionScript 2.0's set-up (`__Locale.stringsActions`'s `#initclip`).
    pub fn as2_setup(&self) -> String {
        let q = quote;
        let mut s = format!(
            "mx.lang.Locale.setFlaName({});\nmx.lang.Locale.setDefaultLang({});\n",
            q(&self.fla),
            q(&self.default)
        );
        for (c, p) in &self.paths {
            s.push_str(&format!("mx.lang.Locale.addXMLPath({}, {});\n", q(c), q(p)));
        }
        s.push_str(if self.automatic {
            "mx.lang.Locale.initialize();\n"
        } else {
            "mx.lang.Locale.autoReplace = false;\n"
        });
        s
    }

    /// ActionScript 3.0's set-up, last in the main timeline class's constructor.
    pub fn as3_setup(&self) -> String {
        let q = quote;
        let mut s = format!("fl.lang.Locale.setDefaultLang({});\n", q(&self.default));
        for (c, p) in &self.paths {
            s.push_str(&format!("fl.lang.Locale.addXMLPath({}, {});\n", q(c), q(p)));
        }
        s.push_str(if self.automatic {
            "fl.lang.Locale.initialize();\nfl.lang.Locale.loadLanguageXML(\"\");\n"
        } else {
            "fl.lang.Locale.autoReplace = false;\n"
        });
        s
    }
}

/// ActionScript 2.0's code for a text field `name` with string `id`, in its keyframe's script.
pub fn as2_field(name: &str, id: &str) -> String {
    format!(
        "if (mx.lang.Locale.checkXMLStatus() == true) {{\n\t{name}.text = mx.lang.Locale.loadString({id});\n}} else {{\n\tmx.lang.Locale.addDelayedInstance({name}, {id});\n}}\n",
        id = quote(id)
    )
}

fn quote(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// The symbol legacy 5.5 publishes the ActionScript 2.0 set-up in: `__Locale.stringsActions`, an
/// empty movie clip exported for ActionScript in the first frame whose `#initclip` runs `code`.
/// Added to `doc` (a copy being published).
pub fn add_as2_setup_symbol(doc: &mut Document, code: &str) -> Result<(), Error> {
    const NAME: &str = "__Locale.stringsActions";
    let (c, _) = crate::library::new_symbol(doc, Some(NAME), crate::symbol::Kind::MovieClip, 0)?;
    crate::apply(doc, &c)?;
    let path = crate::library::file_of(doc, NAME).ok_or(Error::NoSymbol)?;
    let it = &mut doc.symbols.get_mut(&path).ok_or(Error::NoSymbol)?.item;
    it.linkage_export_for_as = Some(true);
    it.linkage_identifier = Some(NAME.to_owned());
    let f = it
        .timeline
        .as_mut()
        .and_then(|l| l.iter_mut().next())
        .and_then(|t| t.layers.as_mut())
        .and_then(|l| l.iter_mut().next())
        .and_then(|l| l.frames.as_mut())
        .and_then(|f| f.iter_mut().next())
        .ok_or(Error::NoSymbol)?;
    f.set_script(Some(&format!("#initclip\n{code}#endinitclip\n")));
    Ok(())
}
