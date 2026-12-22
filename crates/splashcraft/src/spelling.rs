//! Text ▸ Check Spelling and Text ▸ Spelling Setup, as legacy 5.5 lays them out (its
//! `Spelling.eve`, `SpellingSetup.eve`, `PersonalDictionary.eve`). Setup's defaults are the ones
//! legacy 5.5 showed.
//!
//! Words are checked against Hunspell dictionaries (`spellbook`), found in the system's dictionary
//! folders and SplashCraft's own `Dictionaries` folder (legacy 5.5's own dictionaries are in a
//! proprietary format). The personal dictionary is a text file, one word a line.
//! Change and Delete edit the place the word was found in (a text field, layer, frame
//! label, frame script or library item), each one History step.

use crate::modal::{DialogButton as _, ShowModal as _};
use std::collections::HashSet;
use std::path::PathBuf;

use ide_command::{Command as Cmd, ElementPath};
use ide_model::{Document, Item, PageElement, TimelineRef};

use crate::session::Session;

/// Spelling Setup's settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Setup {
    // Document options
    pub text_fields: bool,
    pub scene_layer_names: bool,
    pub frame_labels: bool,
    pub as_strings: bool,
    pub symbol_names: bool,
    pub current_scene_only: bool,
    pub single_letter_fields: bool,
    pub movie_explorer: bool,
    pub select_on_stage: bool,
    /// Ticked dictionaries (their codes, such as `en_US`).
    pub dictionaries: Vec<String>,
    /// The personal dictionary's file (`None`: the default one).
    pub personal_path: Option<PathBuf>,
    // Checking options
    pub ignore_non_alpha: bool,
    pub ignore_numbers: bool,
    pub ignore_addresses: bool,
    pub ignore_uppercase: bool,
    pub ignore_mixed_case: bool,
    pub ignore_capped: bool,
    pub ignore_possessives: bool,
    pub find_duplicates: bool,
    pub split_contracted: bool,
    pub split_hyphenated: bool,
    pub split_words: bool,
    pub suggest_split: bool,
    pub suggest_phonetic: bool,
    pub suggest_typographical: bool,
}

impl Default for Setup {
    /// What legacy 5.5 showed: text fields, frame labels, ActionScript strings and Select text on
    /// stage; American English; non-alphabetic, UPPERCASE words and possessives ignored; duplicates
    /// found, contracted and hyphenated words split, split and typographical suggestions.
    fn default() -> Self {
        Self {
            text_fields: true,
            scene_layer_names: false,
            frame_labels: true,
            as_strings: true,
            symbol_names: false,
            current_scene_only: false,
            single_letter_fields: false,
            movie_explorer: false,
            select_on_stage: true,
            dictionaries: vec!["en_US".into()],
            personal_path: None,
            ignore_non_alpha: true,
            ignore_numbers: false,
            ignore_addresses: false,
            ignore_uppercase: true,
            ignore_mixed_case: false,
            ignore_capped: false,
            ignore_possessives: true,
            find_duplicates: true,
            split_contracted: true,
            split_hyphenated: true,
            split_words: false,
            suggest_split: true,
            suggest_phonetic: false,
            suggest_typographical: true,
        }
    }
}

macro_rules! setup_flags {
    ($($f:ident),*) => {
        impl Setup {
            fn to_json(&self) -> serde_json::Value {
                let mut o = serde_json::Map::new();
                $( o.insert(stringify!($f).into(), self.$f.into()); )*
                o.insert("dictionaries".into(), self.dictionaries.clone().into());
                if let Some(p) = &self.personal_path {
                    o.insert("personal_path".into(), p.to_string_lossy().into_owned().into());
                }
                o.into()
            }
            fn from_json(v: &serde_json::Value) -> Self {
                let mut s = Self::default();
                $( if let Some(b) = v.get(stringify!($f)).and_then(|b| b.as_bool()) { s.$f = b; } )*
                if let Some(d) = v.get("dictionaries").and_then(|d| d.as_array()) {
                    s.dictionaries = d.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect();
                }
                s.personal_path = v.get("personal_path").and_then(|p| p.as_str()).map(PathBuf::from);
                s
            }
        }
    };
}
setup_flags!(
    text_fields,
    scene_layer_names,
    frame_labels,
    as_strings,
    symbol_names,
    current_scene_only,
    single_letter_fields,
    movie_explorer,
    select_on_stage,
    ignore_non_alpha,
    ignore_numbers,
    ignore_addresses,
    ignore_uppercase,
    ignore_mixed_case,
    ignore_capped,
    ignore_possessives,
    find_duplicates,
    split_contracted,
    split_hyphenated,
    split_words,
    suggest_split,
    suggest_phonetic,
    suggest_typographical
);

/// SplashCraft's settings folder (the Commands folder's parent).
pub(crate) fn config_dir() -> Option<PathBuf> {
    #[cfg(not(target_arch = "wasm32"))]
    return crate::commands_dir().and_then(|d| d.parent().map(PathBuf::from));
    #[cfg(target_arch = "wasm32")]
    None
}

/// A Hunspell dictionary found on the system.
#[derive(Debug, Clone, PartialEq)]
pub struct DictFile {
    /// Its code (file stem), such as `en_US`.
    pub code: String,
    pub aff: PathBuf,
    pub dic: PathBuf,
}

impl DictFile {
    /// The name legacy 5.5 would list it under ("American English"), else its code.
    pub fn name(&self) -> String {
        let n = match self.code.replace('-', "_").as_str() {
            "en_US" => "American English",
            "en_GB" => "British English",
            "en_CA" => "Canadian",
            "en_AU" => "Australian English",
            "en_ZA" => "South African English",
            "pt_BR" => "Brazilian Portuguese",
            "pt_PT" => "Iberian Portuguese",
            "ca" | "ca_ES" => "Catalan",
            "da" | "da_DK" => "Danish",
            "nl" | "nl_NL" => "Dutch",
            "fi" | "fi_FI" => "Finnish",
            "fr" | "fr_FR" => "French",
            "de" | "de_DE" => "German",
            "de_DE_frami" => "German (New Spelling)",
            "it" | "it_IT" => "Italian",
            "nb" | "nb_NO" => "Norwegian",
            "es" | "es_ES" => "Spanish",
            "sv" | "sv_SE" => "Swedish",
            _ => return self.code.clone(),
        };
        n.to_owned()
    }
}

/// The dictionaries in the system's Hunspell folders and SplashCraft's `Dictionaries`.
pub fn find_dictionaries() -> Vec<DictFile> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(c) = config_dir() {
        dirs.push(c.join("Dictionaries"));
    }
    if let Some(h) = std::env::var_os("HOME").map(PathBuf::from) {
        dirs.push(h.join("Library/Spelling"));
        dirs.push(h.join(".local/share/hunspell"));
    }
    for d in [
        "/usr/share/hunspell",
        "/usr/share/myspell",
        "/usr/share/myspell/dicts",
        "/usr/local/share/hunspell",
        "/Library/Spelling",
    ] {
        dirs.push(PathBuf::from(d));
    }
    let mut out: Vec<DictFile> = Vec::new();
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        let mut found: Vec<DictFile> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "dic"))
            .filter_map(|dic| {
                let aff = dic.with_extension("aff");
                let code = dic.file_stem()?.to_string_lossy().into_owned();
                (aff.is_file() && !out.iter().any(|f| f.code == code)).then_some(DictFile {
                    code,
                    aff,
                    dic,
                })
            })
            .collect();
        found.sort_by(|a, b| a.code.cmp(&b.code));
        out.extend(found);
    }
    out
}

/// A file's text: UTF-8, else Latin-1 (older Hunspell dictionaries).
fn read_text(p: &std::path::Path) -> Option<String> {
    let b = std::fs::read(p).ok()?;
    Some(String::from_utf8(b.clone()).unwrap_or_else(|_| b.iter().map(|&c| c as char).collect()))
}

/// The application's spelling state: Setup, the loaded dictionaries, the personal
/// dictionary and the words ignored with Ignore All.
#[derive(Default)]
pub struct Spelling {
    pub setup: Setup,
    /// Setup has been seen or saved (legacy 5.5 shows it before the first check).
    pub configured: bool,
    loaded: Option<(Vec<String>, Vec<spellbook::Dictionary>)>,
    pub personal: Vec<String>,
    pub ignored: HashSet<String>,
}

impl std::fmt::Debug for Spelling {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Spelling")
            .field("setup", &self.setup)
            .finish_non_exhaustive()
    }
}

impl Spelling {
    /// The saved settings and personal dictionary.
    pub fn load() -> Self {
        let mut s = Self::default();
        if let Some(v) = config_dir()
            .and_then(|d| read_text(&d.join("spelling.json")))
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        {
            s.setup = Setup::from_json(&v);
            s.configured = true;
        }
        s.personal = s.read_personal();
        s
    }

    fn personal_file(&self) -> Option<PathBuf> {
        self.setup
            .personal_path
            .clone()
            .or_else(|| config_dir().map(|d| d.join("Personal Dictionary.txt")))
    }

    fn read_personal(&self) -> Vec<String> {
        self.personal_file()
            .and_then(|p| read_text(&p))
            .map(|t| {
                t.lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Saves Setup's settings and the personal dictionary.
    pub fn save(&mut self) -> Result<(), String> {
        self.configured = true;
        let Some(dir) = config_dir() else {
            return Ok(());
        };
        let e = |e: std::io::Error| e.to_string();
        std::fs::create_dir_all(&dir).map_err(e)?;
        let text = serde_json::to_string_pretty(&self.setup.to_json()).unwrap_or_default();
        crate::write_file(dir.join("spelling.json"), text).map_err(e)?;
        self.save_personal()
    }

    pub fn save_personal(&self) -> Result<(), String> {
        let Some(p) = self.personal_file() else {
            return Ok(());
        };
        if self.personal.is_empty() && !p.exists() {
            return Ok(());
        }
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let mut t = self.personal.join("\n");
        t.push('\n');
        crate::write_file(&p, t).map_err(|e| format!("{}: {e}", p.display()))
    }

    /// Setup changed the personal dictionary's file: read it again.
    pub fn reload_personal(&mut self) {
        self.personal = self.read_personal();
    }

    /// Loads the ticked dictionaries (again when Setup changed them). An error names the
    /// ones that couldn't be read.
    fn load_dictionaries(&mut self) -> Result<(), String> {
        let want = self.setup.dictionaries.clone();
        if self.loaded.as_ref().is_none_or(|(k, _)| *k != want) {
            let found = find_dictionaries();
            let mut dicts = Vec::new();
            let mut bad = Vec::new();
            for code in &want {
                let Some(f) = found.iter().find(|f| f.code == *code) else {
                    continue;
                };
                match (read_text(&f.aff), read_text(&f.dic)) {
                    (Some(a), Some(d)) => match spellbook::Dictionary::new(&a, &d) {
                        Ok(x) => dicts.push(x),
                        Err(e) => bad.push(format!("{}: {e}", f.name())),
                    },
                    _ => bad.push(f.name()),
                }
            }
            self.loaded = Some((want, dicts));
            if !bad.is_empty() {
                return Err(format!("Couldn't read {}.", bad.join(", ")));
            }
        }
        Ok(())
    }

    fn dicts(&self) -> &[spellbook::Dictionary] {
        self.loaded.as_ref().map_or(&[], |(_, d)| d.as_slice())
    }

    fn known(&self, w: &str) -> bool {
        self.ignored.contains(w)
            || self
                .personal
                .iter()
                .any(|p| p == w || p.eq_ignore_ascii_case(w))
            || self.dicts().iter().any(|d| d.check(w))
    }

    /// Whether `word` is spelled correctly under Setup's checking options.
    fn word_ok(&self, word: &str) -> bool {
        let o = &self.setup;
        let letters: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
        if letters.is_empty() {
            return o.ignore_non_alpha;
        }
        if o.ignore_numbers && word.chars().any(|c| c.is_numeric()) {
            return true;
        }
        let upper = letters.iter().all(|c| c.is_uppercase());
        if o.ignore_uppercase && upper && letters.len() > 1 {
            return true;
        }
        let rest_upper = letters.iter().skip(1).any(|c| c.is_uppercase());
        if o.ignore_mixed_case && rest_upper && !upper {
            return true;
        }
        if o.ignore_capped && letters[0].is_uppercase() && !rest_upper {
            return true;
        }
        if self.known(word) {
            return true;
        }
        if o.ignore_possessives {
            for s in ["'s", "’s", "'", "’"] {
                if let Some(stem) = word.strip_suffix(s)
                    && !stem.is_empty()
                    && self.known(stem)
                {
                    return true;
                }
            }
        }
        let parts_ok = |sep: &[char]| {
            let parts: Vec<&str> = word.split(sep).filter(|p| !p.is_empty()).collect();
            parts.len() > 1 && parts.iter().all(|p| self.word_ok(p))
        };
        if o.split_hyphenated && word.contains('-') && parts_ok(&['-']) {
            return true;
        }
        if o.split_contracted && word.contains(['\'', '’']) && parts_ok(&['\'', '’']) {
            return true;
        }
        false
    }

    /// Suggestions for `word`, as Setup's options ask.
    fn suggest(&self, word: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        if self.setup.suggest_typographical || self.setup.suggest_phonetic {
            for d in self.dicts() {
                let mut v = Vec::new();
                d.suggest(word, &mut v);
                for s in v {
                    if !out.contains(&s) {
                        out.push(s);
                    }
                }
            }
        }
        if self.setup.suggest_split {
            let cs: Vec<char> = word.chars().collect();
            for k in 1..cs.len() {
                let (a, b): (String, String) = (cs[..k].iter().collect(), cs[k..].iter().collect());
                if a.chars().count() > 1
                    && b.chars().count() > 1
                    && self.known(&a)
                    && self.known(&b)
                {
                    let s = format!("{a} {b}");
                    if !out.contains(&s) {
                        out.push(s);
                    }
                }
            }
        }
        out
    }
}

/// Where a checked text is.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    Text(ElementPath),
    Layer(TimelineRef, usize),
    /// A keyframe's label: timeline, layer, start frame.
    Label(TimelineRef, usize, u32),
    /// A keyframe's script: timeline, layer, start frame.
    Script(TimelineRef, usize, u32),
    Scene(usize),
    /// A library item's name (its full name).
    Item(String),
}

impl Place {
    fn what(&self) -> &'static str {
        match self {
            Self::Text(_) => "Text field",
            Self::Layer(..) => "Layer name",
            Self::Label(..) => "Frame label",
            Self::Script(..) => "ActionScript",
            Self::Scene(_) => "Scene name",
            Self::Item(_) => "Library item name",
        }
    }
}

/// A text to check: the parts of it to check (character ranges).
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub place: Place,
    pub text: Vec<char>,
    pub spans: Vec<(usize, usize)>,
}

/// The string literals of a script (character ranges inside the quotes), comments
/// skipped.
fn script_strings(s: &[char]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < s.len() {
        match s[i] {
            '/' if s.get(i + 1) == Some(&'/') => {
                while i < s.len() && s[i] != '\n' && s[i] != '\r' {
                    i += 1;
                }
            }
            '/' if s.get(i + 1) == Some(&'*') => {
                i += 2;
                while i < s.len() && !(s[i] == '*' && s.get(i + 1) == Some(&'/')) {
                    i += 1;
                }
                i += 2;
            }
            q @ ('"' | '\'') => {
                let start = i + 1;
                i += 1;
                while i < s.len() && s[i] != q && s[i] != '\n' {
                    if s[i] == '\\' {
                        i += 1;
                    }
                    i += 1;
                }
                out.push((start, i.min(s.len())));
                i += 1;
            }
            _ => i += 1,
        }
    }
    out
}

/// Text fields in an element list (groups' members too).
fn text_paths(
    list: &ide_model::List<PageElement>,
    base: &ElementPath,
    out: &mut Vec<(ElementPath, String)>,
) {
    for (i, it) in list.items.iter().enumerate() {
        let Item::Typed(e) = it else { continue };
        let mut p = base.clone();
        p.element.push(i);
        match e {
            PageElement::Text(t) => {
                let s: String = ide_command::text::chars(t).iter().map(|c| c.0).collect();
                out.push((p, s));
            }
            PageElement::Group(g) => {
                if let Some(m) = &g.members {
                    text_paths(m, &p, out);
                }
            }
            _ => {}
        }
    }
}

/// The texts Setup asks to check, in order: each scene (or the current one), then the
/// library's symbols; names and labels before the frames' contents.
pub fn sources(doc: &Document, setup: &Setup, current_scene: usize) -> Vec<Source> {
    let mut out = Vec::new();
    let whole = |place: Place, text: &str| {
        let text: Vec<char> = text.chars().collect();
        let n = text.len();
        Source {
            place,
            text,
            spans: vec![(0, n)],
        }
    };
    let mut timelines: Vec<TimelineRef> = Vec::new();
    let scenes = doc.dom.timelines.as_ref().map_or(0, |l| l.items.len());
    for i in 0..scenes {
        if !setup.current_scene_only || i == current_scene {
            timelines.push(TimelineRef::Scene(i));
        }
    }
    for f in doc.symbols.values() {
        if let Some(n) = &f.item.name {
            timelines.push(TimelineRef::Symbol(n.clone()));
        }
    }
    for t in timelines {
        let Some(tl) = doc.timeline(&t) else { continue };
        if setup.scene_layer_names
            && let TimelineRef::Scene(i) = t
            && let Some(n) = &tl.name
        {
            out.push(whole(Place::Scene(i), n));
        }
        for (li, layer) in tl.layers.iter().flat_map(|l| l.items.iter()).enumerate() {
            let Item::Typed(layer) = layer else { continue };
            if setup.scene_layer_names
                && let Some(n) = &layer.name
            {
                out.push(whole(Place::Layer(t.clone(), li), n));
            }
            for (ki, fr) in layer.frames.iter().flat_map(|l| l.iter()).enumerate() {
                let start = fr.index.unwrap_or(0);
                if setup.frame_labels
                    && let Some(n) = &fr.name
                {
                    out.push(whole(Place::Label(t.clone(), li, start), n));
                }
                if setup.as_strings
                    && let Some(sc) = fr.script()
                {
                    let text: Vec<char> = sc.chars().collect();
                    let spans = script_strings(&text);
                    if !spans.is_empty() {
                        out.push(Source {
                            place: Place::Script(t.clone(), li, start),
                            text,
                            spans,
                        });
                    }
                }
                if setup.text_fields
                    && let Some(els) = &fr.elements
                {
                    let base = ElementPath {
                        timeline: t.clone(),
                        layer: li,
                        keyframe: ki,
                        element: Vec::new(),
                    };
                    let mut found = Vec::new();
                    text_paths(els, &base, &mut found);
                    for (p, s) in found {
                        if !setup.single_letter_fields && s.trim().chars().count() <= 1 {
                            continue;
                        }
                        out.push(whole(Place::Text(p), &s));
                    }
                }
            }
        }
    }
    if setup.symbol_names {
        let names = doc
            .symbols
            .values()
            .filter_map(|f| f.item.name.clone())
            .chain(
                [&doc.dom.media, &doc.dom.fonts]
                    .into_iter()
                    .flatten()
                    .flat_map(|l| l.iter())
                    .filter_map(|m| m.name.clone()),
            );
        for n in names {
            // Only the item's own name, not its folders'.
            let leaf = n.rsplit('/').next().unwrap_or(&n).to_owned();
            let text: Vec<char> = n.chars().collect();
            let k = text.len() - leaf.chars().count();
            out.push(Source {
                place: Place::Item(n.clone()),
                spans: vec![(k, text.len())],
                text,
            });
        }
    }
    out
}

/// The words of `text[span]`: (start, end) character ranges. Internet and file
/// addresses are left out when Setup ignores them.
fn words(text: &[char], span: (usize, usize), ignore_addresses: bool) -> Vec<(usize, usize)> {
    let is_word = |c: char| c.is_alphanumeric() || matches!(c, '\'' | '’' | '-' | '_');
    let mut out = Vec::new();
    let mut i = span.0;
    let end = span.1.min(text.len());
    while i < end {
        if text[i].is_whitespace() {
            i += 1;
            continue;
        }
        // One whitespace-separated chunk.
        let c0 = i;
        while i < end && !text[i].is_whitespace() {
            i += 1;
        }
        let chunk: String = text[c0..i].iter().collect();
        if ignore_addresses
            && (chunk.contains("://")
                || chunk.starts_with("www.")
                || chunk.contains('@')
                || chunk.contains('/')
                || chunk.contains('\\'))
        {
            continue;
        }
        let mut j = c0;
        while j < i {
            if !is_word(text[j]) {
                j += 1;
                continue;
            }
            let s = j;
            while j < i && is_word(text[j]) {
                j += 1;
            }
            // Quotes and hyphens around a word aren't part of it.
            let (mut a, mut b) = (s, j);
            while a < b && matches!(text[a], '\'' | '’' | '-' | '_') {
                a += 1;
            }
            while b > a && matches!(text[b - 1], '\'' | '’' | '-' | '_') {
                b -= 1;
            }
            if a < b {
                out.push((a, b));
            }
        }
    }
    out
}

/// A word Check Spelling stops at.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub source: usize,
    pub start: usize,
    pub end: usize,
    pub word: String,
    /// The same word twice in a row.
    pub duplicate: bool,
}

/// The first misspelled (or doubled) word at or after `(source, offset)`.
fn next_hit(sp: &Spelling, sources: &[Source], from: (usize, usize)) -> Option<Hit> {
    for (si, src) in sources.iter().enumerate().skip(from.0) {
        for &span in &src.spans {
            let ws = words(&src.text, span, sp.setup.ignore_addresses);
            let mut prev: Option<String> = None;
            for (a, b) in ws {
                let w: String = src.text[a..b].iter().collect();
                let skip = si == from.0 && a < from.1;
                let dup = sp.setup.find_duplicates
                    && prev
                        .as_ref()
                        .is_some_and(|p| p.to_lowercase() == w.to_lowercase())
                    && w.chars().any(char::is_alphabetic);
                prev = Some(w.clone());
                if skip {
                    continue;
                }
                if dup && !sp.ignored.contains(&format!("\u{0}{w}")) {
                    return Some(Hit {
                        source: si,
                        start: a,
                        end: b,
                        word: w,
                        duplicate: true,
                    });
                }
                if !sp.word_ok(&w) {
                    return Some(Hit {
                        source: si,
                        start: a,
                        end: b,
                        word: w,
                        duplicate: false,
                    });
                }
            }
        }
    }
    None
}

/// The command that puts `new` in place of characters `start..end` of `src`.
fn replace(
    doc: &Document,
    src: &Source,
    start: usize,
    end: usize,
    new: &str,
) -> Result<(&'static str, Cmd), String> {
    let mut text: Vec<char> = src.text.clone();
    text.splice(start..end, new.chars());
    let s: String = text.iter().collect();
    let err = |e: ide_command::Error| e.to_string();
    match &src.place {
        Place::Text(p) => {
            let Some(PageElement::Text(t)) = ide_command::element(doc, p) else {
                return Err("The text field is gone.".into());
            };
            let t = ide_command::text::replace(t, start, end, new);
            Ok((
                "Check Spelling",
                Cmd::Replace {
                    path: p.clone(),
                    element: Box::new(PageElement::Text(t)),
                },
            ))
        }
        Place::Layer(t, li) => Ok((
            "Layer Name",
            ide_command::layers::set_layer(doc, t, &[*li], &ide_command::layers::Prop::Name(s))
                .map_err(err)?,
        )),
        Place::Label(t, li, start) => {
            let tl = doc.timeline(t).ok_or("No such timeline.")?;
            let kind = tl
                .layers
                .iter()
                .flat_map(|l| l.iter())
                .nth(*li)
                .and_then(|l| {
                    l.frames
                        .iter()
                        .flat_map(|f| f.iter())
                        .find(|f| f.index.unwrap_or(0) == *start)
                })
                .and_then(|f| f.label_type.clone());
            let kind = match kind.as_deref() {
                Some("comment") => ide_command::frames::LabelType::Comment,
                Some("anchor") => ide_command::frames::LabelType::Anchor,
                _ => ide_command::frames::LabelType::Name,
            };
            let op = ide_command::frames::Op::Label(*start, Some((s, kind)));
            Ok((
                "Frame Label",
                ide_command::frames::apply(doc, t, &[*li], &op, crate::session::now())
                    .map_err(err)?,
            ))
        }
        Place::Script(t, li, start) => {
            let op = ide_command::frames::Op::Script(*start, Some(s));
            Ok((
                "Actions",
                ide_command::frames::apply(doc, t, &[*li], &op, crate::session::now())
                    .map_err(err)?,
            ))
        }
        Place::Item(name) => {
            let leaf = s.rsplit('/').next().unwrap_or(&s);
            Ok((
                "Rename",
                ide_command::library::rename(doc, name, leaf, crate::session::now())
                    .map_err(err)?,
            ))
        }
        Place::Scene(_) => Err("Rename the scene in the Scene panel.".into()),
    }
}

/// The Check Spelling dialog while it is open.
#[derive(Debug, Default)]
pub struct CheckDialog {
    sources: Vec<Source>,
    /// Where checking goes on from: (source, character).
    pos: (usize, usize),
    hit: Option<Hit>,
    change_to: String,
    suggestions: Vec<String>,
    /// Checking reached the end.
    done: bool,
    error: Option<String>,
    /// Setup's "Show in Movie Explorer panel": the text field found, for the Movie Explorer
    /// to select (handed over when the dialog is drawn).
    reveal: Option<crate::movie_explorer::Reveal>,
}

impl CheckDialog {
    pub fn new(s: &mut Session, sp: &mut Spelling) -> Self {
        let scene = match &s.path.first().map(|e| &e.timeline) {
            Some(TimelineRef::Scene(i)) => *i,
            _ => 0,
        };
        let mut d = Self {
            sources: sources(&s.doc, &sp.setup, scene),
            ..Default::default()
        };
        d.advance(s, sp);
        d
    }

    /// Finds the next word to stop at from `pos`.
    fn advance(&mut self, s: &mut Session, sp: &mut Spelling) {
        if sp.setup.dictionaries.is_empty() {
            self.error = Some("Choose a dictionary in Spelling Setup.".into());
        }
        if let Err(e) = sp.load_dictionaries() {
            self.error = Some(e);
        }
        if sp.dicts().is_empty() && self.error.is_none() {
            self.error = Some("No dictionaries were found (Hunspell .aff/.dic files).".into());
        }
        self.hit = next_hit(sp, &self.sources, self.pos);
        match &self.hit {
            Some(h) => {
                self.suggestions = if h.duplicate {
                    Vec::new()
                } else {
                    sp.suggest(&h.word)
                };
                self.change_to = if h.duplicate {
                    String::new()
                } else {
                    self.suggestions
                        .first()
                        .cloned()
                        .unwrap_or_else(|| h.word.clone())
                };
                if sp.setup.select_on_stage {
                    self.show_on_stage(s);
                }
                if sp.setup.movie_explorer
                    && let Place::Text(p) = &self.sources[h.source].place
                    && let Some(&e) = p.element.first()
                {
                    self.reveal = Some((p.timeline.clone(), p.layer, p.keyframe, e));
                }
            }
            None => self.done = true,
        }
    }

    /// Selects the text field the word is in, when it is on the timeline being edited.
    fn show_on_stage(&self, s: &mut Session) {
        let Some(h) = &self.hit else { return };
        let Place::Text(p) = &self.sources[h.source].place else {
            return;
        };
        if p.timeline != s.current().timeline || p.element.len() != 1 {
            return;
        }
        let start = s
            .timeline()
            .and_then(|tl| tl.layers.as_ref()?.iter().nth(p.layer))
            .and_then(|l| l.frames.as_ref()?.iter().nth(p.keyframe))
            .and_then(|f| f.index);
        s.exit_group();
        if let Some(f) = start {
            s.set_frame(f);
        }
        s.selection = vec![ide_render::ElementRef {
            layer: p.layer,
            keyframe: p.keyframe,
            element: p.element[0],
        }];
    }

    /// Applies a change of the current word to `new` and goes on after it.
    fn change(&mut self, s: &mut Session, sp: &mut Spelling, new: &str, all: bool) {
        let Some(h) = self.hit.clone() else { return };
        let mut todo = vec![(h.source, h.start, h.end)];
        if all {
            // Every later occurrence of the word (as a whole word).
            for (si, src) in self.sources.iter().enumerate().skip(h.source) {
                for &span in &src.spans {
                    for (a, b) in words(&src.text, span, false) {
                        if (si, a) > (h.source, h.start)
                            && src.text[a..b].iter().collect::<String>() == h.word
                        {
                            todo.push((si, a, b));
                        }
                    }
                }
            }
        }
        // Back to front, so earlier offsets stay right.
        todo.sort();
        let delta = new.chars().count() as isize - (h.end - h.start) as isize;
        let mut cmds = Vec::new();
        let mut label = "Check Spelling";
        let mut doc = (*s.doc).clone();
        for &(si, a, b) in todo.iter().rev() {
            let src = &self.sources[si];
            match replace(&doc, src, a, b, new) {
                Ok((l, c)) => {
                    if ide_command::apply(&mut doc, &c).is_ok() {
                        let mut text = src.text.clone();
                        text.splice(a..b, new.chars());
                        self.sources[si].text = text;
                        cmds.push(c);
                        label = l;
                    }
                }
                Err(e) => self.error = Some(e),
            }
        }
        if !cmds.is_empty() {
            let one = if cmds.len() == 1 { cmds.pop() } else { None };
            let cmd = one.unwrap_or(Cmd::Batch(cmds));
            if let Err(e) = s.edit(label, cmd) {
                self.error = Some(e);
            }
        }
        // Script and name spans shifted: the source's spans after the change move too.
        let src = &mut self.sources[h.source];
        for sp in &mut src.spans {
            if sp.0 > h.start {
                sp.0 = (sp.0 as isize + delta).max(0) as usize;
            }
            if sp.1 > h.start {
                sp.1 = (sp.1 as isize + delta).max(0) as usize;
            }
        }
        self.pos = (
            h.source,
            (h.start as isize + delta.max(0) + (h.end - h.start) as isize) as usize,
        );
        self.advance(s, sp);
    }

    /// Draws the dialog; returns false when closed, or `Some(true)` to open Setup.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        s: &mut Session,
        sp: &mut Spelling,
    ) -> (bool, bool) {
        if let Some(r) = self.reveal.take() {
            crate::movie_explorer::request_reveal(ctx, r);
        }
        let mut open = true;
        let mut close = false;
        let mut setup = false;
        enum Act {
            Ignore,
            IgnoreAll,
            Change,
            ChangeAll,
            Delete,
            Add,
        }
        let mut act = None;
        egui::Window::new("Check Spelling")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                if self.done {
                    ui.label("Spelling check completed.");
                    if let Some(e) = &self.error {
                        ui.colored_label(ui.visuals().error_fg_color, e);
                    }
                    ui.horizontal(|ui| {
                        if ui.button("OK").only_clicked() {
                            close = true;
                        }
                    });
                    return;
                }
                let Some(h) = self.hit.clone() else { return };
                let place = &self.sources[h.source].place;
                ui.label(if h.duplicate {
                    format!("Duplicate word: ({})", place.what())
                } else {
                    format!("Word not found: ({})", place.what())
                });
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(260.0);
                        ui.add_enabled(
                            false,
                            egui::TextEdit::singleline(&mut h.word.clone())
                                .desired_width(f32::INFINITY),
                        );
                        ui.horizontal(|ui| {
                            ui.label("Change to:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.change_to)
                                    .desired_width(f32::INFINITY),
                            );
                        });
                        ui.label("Suggestions:");
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            ui.set_min_size(egui::vec2(250.0, 112.0));
                            egui::ScrollArea::vertical()
                                .max_height(112.0)
                                .show(ui, |ui| {
                                    for sug in &self.suggestions {
                                        let on = *sug == self.change_to;
                                        let r = ui.selectable_label(on, sug);
                                        if r.clicked() {
                                            self.change_to = sug.clone();
                                        }
                                        if r.double_clicked() {
                                            act = Some(Act::Change);
                                        }
                                    }
                                    if self.suggestions.is_empty() && !h.duplicate {
                                        ui.weak("(no suggestions)");
                                    }
                                });
                        });
                    });
                    ui.vertical(|ui| {
                        let w = [110.0, 20.0];
                        let editable = !matches!(place, Place::Scene(_));
                        if ui
                            .add_enabled(!h.duplicate, egui::Button::new("Add to Personal"))
                            .clicked()
                        {
                            act = Some(Act::Add);
                        }
                        // Enter is Ignore (legacy 5.5).
                        if ui.add_sized(w, egui::Button::new("Ignore")).ok_clicked() {
                            act = Some(Act::Ignore);
                        }
                        if ui.add_sized(w, egui::Button::new("Ignore All")).clicked() {
                            act = Some(Act::IgnoreAll);
                        }
                        if ui
                            .add_enabled(editable, egui::Button::new("Change").min_size(w.into()))
                            .clicked()
                        {
                            act = Some(Act::Change);
                        }
                        if ui
                            .add_enabled(
                                editable && !h.duplicate,
                                egui::Button::new("Change All").min_size(w.into()),
                            )
                            .clicked()
                        {
                            act = Some(Act::ChangeAll);
                        }
                        if ui
                            .add_enabled(editable, egui::Button::new("Delete").min_size(w.into()))
                            .clicked()
                        {
                            act = Some(Act::Delete);
                        }
                    });
                });
                if let Some(e) = &self.error {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Setup…").clicked() {
                        setup = true;
                    }
                    if ui.button("Close").cancel_clicked() {
                        close = true;
                    }
                });
            });
        if let (Some(a), Some(h)) = (act, self.hit.clone()) {
            self.error = None;
            match a {
                Act::Ignore => {
                    self.pos = (h.source, h.end);
                    self.advance(s, sp);
                }
                Act::IgnoreAll => {
                    sp.ignored.insert(if h.duplicate {
                        format!("\u{0}{}", h.word)
                    } else {
                        h.word.clone()
                    });
                    self.pos = (h.source, h.end);
                    self.advance(s, sp);
                }
                Act::Add => {
                    if !sp.personal.contains(&h.word) {
                        sp.personal.push(h.word.clone());
                        if let Err(e) = sp.save_personal() {
                            self.error = Some(e);
                        }
                    }
                    self.pos = (h.source, h.end);
                    self.advance(s, sp);
                }
                Act::Change | Act::ChangeAll => {
                    let new = self.change_to.clone();
                    self.change(s, sp, &new, matches!(a, Act::ChangeAll));
                }
                Act::Delete => {
                    // The word and the space before it (or after it, at the start).
                    let t = &self.sources[h.source].text;
                    let (mut a, mut b) = (h.start, h.end);
                    if a > 0 && t[a - 1] == ' ' {
                        a -= 1;
                    } else if b < t.len() && t[b] == ' ' {
                        b += 1;
                    }
                    self.hit = Some(Hit {
                        start: a,
                        end: b,
                        ..h
                    });
                    self.change(s, sp, "", false);
                }
            }
        }
        (open && !close, setup)
    }
}

/// The Spelling Setup dialog while it is open (a copy of the settings until OK).
#[derive(Debug)]
pub struct SetupDialog {
    setup: Setup,
    found: Vec<DictFile>,
    path: String,
    /// Edit Personal Dictionary's text while it is open.
    personal: Option<String>,
    error: Option<String>,
}

impl SetupDialog {
    pub fn new(sp: &Spelling) -> Self {
        let path = sp
            .personal_file()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        Self {
            setup: sp.setup.clone(),
            found: {
                let mut f = find_dictionaries();
                f.sort_by_key(|d| (d.name(), d.code.clone()));
                f
            },
            path,
            personal: None,
            error: None,
        }
    }

    /// Draws the dialog; false once it is closed.
    pub fn show(&mut self, ctx: &egui::Context, sp: &mut Spelling) -> bool {
        let mut open = true;
        let mut done: Option<bool> = None;
        egui::Window::new("Spelling Setup")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show_modal(ctx, |ui| {
                let o = &mut self.setup;
                ui.horizontal_top(|ui| {
                    ui.group(|ui| {
                        ui.vertical(|ui| {
                            ui.label("Document options");
                            ui.checkbox(&mut o.text_fields, "Check text fields content");
                            ui.checkbox(&mut o.scene_layer_names, "Check scene and layer names");
                            ui.checkbox(&mut o.frame_labels, "Check frame labels/comments");
                            ui.checkbox(&mut o.as_strings, "Check strings in ActionScript");
                            ui.checkbox(&mut o.symbol_names, "Check symbol/bitmap names");
                            ui.checkbox(&mut o.current_scene_only, "Check current scene only");
                            ui.checkbox(
                                &mut o.single_letter_fields,
                                "Check single letter text fields",
                            );
                            ui.checkbox(&mut o.movie_explorer, "Show in Movie Explorer panel");
                            ui.checkbox(&mut o.select_on_stage, "Select text on stage");
                        });
                    });
                    ui.vertical(|ui| {
                        ui.label("Dictionaries");
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            ui.set_min_size(egui::vec2(180.0, 200.0));
                            egui::ScrollArea::vertical()
                                .max_height(200.0)
                                .show(ui, |ui| {
                                    if self.found.is_empty() {
                                        ui.weak("No Hunspell dictionaries found.");
                                    }
                                    for f in &self.found {
                                        let mut on = o.dictionaries.contains(&f.code);
                                        let name = f.name();
                                        let twice =
                                            self.found.iter().filter(|g| g.name() == name).count()
                                                > 1;
                                        let label = if twice {
                                            format!("{name} ({})", f.code)
                                        } else {
                                            name
                                        };
                                        if ui
                                            .checkbox(&mut on, label)
                                            .on_hover_text(f.dic.to_string_lossy())
                                            .changed()
                                        {
                                            if on {
                                                o.dictionaries.push(f.code.clone());
                                            } else {
                                                o.dictionaries.retain(|c| *c != f.code);
                                            }
                                        }
                                    }
                                });
                        });
                    });
                });
                ui.group(|ui| {
                    ui.set_width(ui.available_width());
                    ui.label("Personal dictionary");
                    ui.horizontal(|ui| {
                        ui.label("Path:");
                        ui.add(egui::TextEdit::singleline(&mut self.path).desired_width(320.0));
                    });
                    if ui.button("Edit Personal Dictionary").clicked() {
                        self.personal = Some(sp.personal.join("\n"));
                    }
                });
                ui.group(|ui| {
                    ui.set_width(ui.available_width());
                    ui.label("Checking options");
                    ui.columns(2, |c| {
                        c[0].checkbox(&mut o.ignore_non_alpha, "Ignore non-alphabetic words");
                        c[0].checkbox(&mut o.ignore_numbers, "Ignore words with numbers");
                        c[0].checkbox(&mut o.ignore_addresses, "Ignore internet/file addresses");
                        c[0].checkbox(&mut o.ignore_uppercase, "Ignore words in UPPERCASE");
                        c[0].checkbox(&mut o.ignore_mixed_case, "Ignore words with MIxedCasE");
                        c[0].checkbox(&mut o.ignore_capped, "Ignore first letter capped words");
                        c[0].checkbox(&mut o.ignore_possessives, "Ignore possessives in words");
                        c[1].checkbox(&mut o.find_duplicates, "Find duplicate words");
                        c[1].checkbox(&mut o.split_contracted, "Split contracted words");
                        c[1].checkbox(&mut o.split_hyphenated, "Split hyphenated words");
                        c[1].checkbox(&mut o.split_words, "Split words (German, Finnish)");
                        c[1].checkbox(&mut o.suggest_split, "Suggest split words");
                        c[1].checkbox(&mut o.suggest_phonetic, "Suggest phonetic matches");
                        c[1].checkbox(
                            &mut o.suggest_typographical,
                            "Suggest typographical matches",
                        );
                    });
                });
                if let Some(e) = &self.error {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
                ui.horizontal(|ui| {
                    if ui.button("OK").ok_clicked() {
                        done = Some(true);
                    }
                    if ui.button("Cancel").cancel_clicked() {
                        done = Some(false);
                    }
                });
            });
        if let Some(text) = &mut self.personal {
            let mut keep = true;
            let mut save = false;
            egui::Window::new("Edit Personal Dictionary")
                .collapsible(false)
                .resizable(false)
                .show_modal(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(320.0)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(text)
                                    .desired_rows(20)
                                    .desired_width(280.0),
                            );
                        });
                    ui.horizontal(|ui| {
                        if ui.button("OK").ok_clicked() {
                            save = true;
                            keep = false;
                        }
                        if ui.button("Cancel").cancel_clicked() {
                            keep = false;
                        }
                    });
                });
            if save {
                sp.personal = text
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_owned)
                    .collect();
                if let Err(e) = sp.save_personal() {
                    self.error = Some(e);
                }
            }
            if !keep {
                self.personal = None;
            }
        }
        match done {
            Some(true) => {
                let path = self.path.trim();
                let new_path = (!path.is_empty()).then(|| PathBuf::from(path));
                let default = config_dir().map(|d| d.join("Personal Dictionary.txt"));
                self.setup.personal_path = new_path.filter(|p| Some(p) != default.as_ref());
                let moved = self.setup.personal_path != sp.setup.personal_path;
                sp.setup = self.setup.clone();
                if moved {
                    sp.reload_personal();
                }
                match sp.save() {
                    Ok(()) => false,
                    Err(e) => {
                        self.error = Some(e);
                        true
                    }
                }
            }
            Some(false) => {
                sp.configured = true;
                false
            }
            None => {
                if !open {
                    sp.configured = true;
                }
                open
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_and_strings() {
        let t: Vec<char> = "Hello, wrld! it's a re-test www.x.com a@b.c 'quoted'"
            .chars()
            .collect();
        let w: Vec<String> = words(&t, (0, t.len()), true)
            .into_iter()
            .map(|(a, b)| t[a..b].iter().collect())
            .collect();
        assert_eq!(w, ["Hello", "wrld", "it's", "a", "re-test", "quoted"]);
        let s: Vec<char> = "// \"no\"\nvar a = \"yes one\"; /* 'no' */ b = 'two';"
            .chars()
            .collect();
        let st: Vec<String> = script_strings(&s)
            .into_iter()
            .map(|(a, b)| s[a..b].iter().collect())
            .collect();
        assert_eq!(st, ["yes one", "two"]);
    }

    /// With a tiny dictionary: misspellings, duplicates, the checking options, and Change
    /// editing a text field's characters.
    #[test]
    fn checks_a_document() {
        let aff = "SET UTF-8\nTRY esianrtolcdugmphbyfvkwz\n";
        let dic = "6\nthe\ncat\nsat\non\nmat\nhello\n";
        let d = spellbook::Dictionary::new(aff, dic).unwrap();
        let mut sp = Spelling::default();
        sp.setup.dictionaries = vec!["test".into()];
        sp.loaded = Some((vec!["test".into()], vec![d]));
        sp.load_dictionaries().unwrap();
        assert!(sp.word_ok("cat"));
        assert!(!sp.word_ok("kat"));
        assert!(sp.word_ok("NASA"), "UPPERCASE ignored");
        assert!(sp.word_ok("cat's"), "possessive");
        assert!(sp.word_ok("cat-mat"), "hyphenated split");
        assert!(sp.word_ok("123"), "non-alphabetic");
        assert!(sp.suggest("kat").contains(&"cat".to_owned()));
        assert!(sp.suggest("thecat").contains(&"the cat".to_owned()));
        let src = |s: &str| {
            let text: Vec<char> = s.chars().collect();
            let n = text.len();
            Source {
                place: Place::Scene(0),
                text,
                spans: vec![(0, n)],
            }
        };
        let srcs = [src("the kat sat"), src("on the the mat")];
        let h = next_hit(&sp, &srcs, (0, 0)).unwrap();
        assert_eq!(
            (h.source, h.start, h.word.as_str(), h.duplicate),
            (0, 4, "kat", false)
        );
        let h = next_hit(&sp, &srcs, (0, h.end)).unwrap();
        assert_eq!(
            (h.source, h.start, h.word.as_str(), h.duplicate),
            (1, 7, "the", true)
        );
        assert_eq!(next_hit(&sp, &srcs, (1, h.end)), None);
        sp.ignored.insert("kat".into());
        assert_eq!(next_hit(&sp, &srcs, (0, 0)).unwrap().source, 1);
    }

    #[test]
    fn setup_round_trips() {
        let mut s = Setup {
            ignore_numbers: true,
            ..Default::default()
        };
        s.dictionaries.push("en_GB".into());
        assert_eq!(Setup::from_json(&s.to_json()), s);
    }
}

#[cfg(test)]
mod system_dictionary {
    use super::*;

    /// The system's American English dictionary, when there is one.
    #[test]
    fn en_us_when_installed() {
        if !find_dictionaries().iter().any(|f| f.code == "en_US") {
            return;
        }
        let mut sp = Spelling::default();
        let t = std::time::Instant::now();
        sp.load_dictionaries().unwrap();
        eprintln!("en_US loaded in {:?}", t.elapsed());
        assert!(sp.word_ok("hello") && sp.word_ok("doesn't") && sp.word_ok("well-known"));
        assert!(!sp.word_ok("wrold"));
        let t = std::time::Instant::now();
        let s = sp.suggest("wrold");
        eprintln!("suggest in {:?}: {s:?}", t.elapsed());
        assert!(s.contains(&"world".to_owned()));
    }
}
