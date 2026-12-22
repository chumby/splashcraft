//! What the script engine already has of a document, so that after each edit it gets only what
//! differs. Building every object of a document again took most of an editing call's time (0.6 s
//! with 150 library items, 11 s with 1,400).
//!
//! - A symbol's timeline is sent when a script first asks for it (`__symbolTimeline`), then
//!   kept up to date. The one being edited always is.
//! - In a timeline sent before, an element, keyframe or layer that is as it was is sent as `0`:
//!   the prelude keeps its object.
//! - A timeline sent before isn't built again here when neither its symbol, nor one it shows
//!   (at any depth), nor anything else its values come from has changed.
//!
//! The prelude's `refresh` and `timeline` are the other side of this: what is said to be as it
//! was here must be what they keep.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use serde_json::{Value, json};

use ide_model::{Document, PageElement, Shared, SymbolFile, TimelineRef};
use ide_render::fonts::FontDb;

use crate::snapshot;

/// A keyframe as it was sent: its own values, then its elements (JSON).
struct Key {
    head: String,
    elements: Vec<Element>,
}

struct Element {
    text: String,
    /// A group with members. A script writes to its members' objects, not to the document:
    /// what it wrote lasts until the next edit, so in the timeline edited they are made again.
    members: bool,
}

struct Layer {
    head: String,
    keys: Vec<Key>,
}

/// A timeline as it was sent.
struct Sent {
    head: String,
    layers: Vec<Layer>,
    /// The library items its elements are of (the prelude links them to the items' objects).
    uses: HashSet<String>,
}

/// What a symbol file's contents show, and the file it was read from.
type Uses = (Shared<SymbolFile>, Vec<String>);

/// What one document object of the script engine has been sent.
#[derive(Default)]
pub struct Known {
    /// The scene and the symbol being edited, then.
    place: Option<(usize, Option<String>)>,
    scenes: Vec<Sent>,
    /// The library items' own values by name, without timelines.
    items: HashMap<String, String>,
    /// The timelines of the symbols a script has asked for, and the edited one's.
    timelines: HashMap<String, Sent>,
    /// What those were built from.
    symbols: BTreeMap<String, Shared<SymbolFile>>,
    rest: Option<Rest>,
    /// By symbol file.
    uses: HashMap<String, Uses>,
}

/// What elements' values come from besides the symbols.
#[derive(Clone)]
struct Rest {
    media: Option<ide_model::List<ide_model::LibItem>>,
    files: BTreeMap<String, Shared<Vec<u8>>>,
    /// Width, view angle, vanishing point.
    perspective: [f64; 4],
    fonts: Option<Arc<FontDb>>,
}

impl Rest {
    fn of(doc: &Document, fonts: Option<&Arc<FontDb>>) -> Self {
        let (x, y) = doc.dom.vanishing_point_3d();
        Self {
            media: doc.dom.media.clone(),
            files: doc.other.files.clone(),
            perspective: [doc.dom.width(), doc.dom.view_angle_3d(), x, y],
            fonts: fonts.cloned(),
        }
    }

    fn holds(&self, doc: &Document, fonts: Option<&Arc<FontDb>>) -> bool {
        let (x, y) = doc.dom.vanishing_point_3d();
        let files = &doc.other.files;
        self.perspective == [doc.dom.width(), doc.dom.view_angle_3d(), x, y]
            && match (&self.fonts, fonts) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
            && self.files.len() == files.len()
            && (self.files.iter().zip(files)).all(|((a, x), (b, y))| a == b && Shared::same(x, y))
            && self.media == doc.dom.media
    }
}

/// Takes the list `name` out of a snapshot's object.
fn take_list(o: &mut Value, name: &str) -> Vec<Value> {
    match o.as_object_mut().and_then(|o| o.remove(name)) {
        Some(Value::Array(l)) => l,
        _ => Vec::new(),
    }
}

/// The library items an element's snapshot names (its members' too).
fn names_in(v: &Value, out: &mut HashSet<String>) {
    match v {
        Value::Object(o) => {
            for (k, v) in o {
                match v {
                    Value::String(s) if k == "__libraryItem" => {
                        if !out.contains(s) {
                            out.insert(s.clone());
                        }
                    }
                    v => names_in(v, out),
                }
            }
        }
        Value::Array(l) => l.iter().for_each(|v| names_in(v, out)),
        _ => {}
    }
}

impl Sent {
    fn new(mut t: Value) -> Self {
        let mut uses = HashSet::new();
        let layers = take_list(&mut t, "layers")
            .into_iter()
            .map(|mut l| {
                let keys = take_list(&mut l, "keyframes")
                    .into_iter()
                    .map(|mut k| {
                        let elements = take_list(&mut k, "elements")
                            .into_iter()
                            .map(|e| {
                                names_in(&e, &mut uses);
                                Element {
                                    text: e.to_string(),
                                    members: (e["members"].as_array())
                                        .is_some_and(|m| !m.is_empty()),
                                }
                            })
                            .collect();
                        Key {
                            head: k.to_string(),
                            elements,
                        }
                    })
                    .collect();
                Layer {
                    head: l.to_string(),
                    keys,
                }
            })
            .collect();
        Self {
            head: t.to_string(),
            layers,
            uses,
        }
    }

    /// This timeline for an engine that has `old` of it: `0` when it is the same. `live`: it is
    /// the one being edited.
    fn since(&self, old: Option<&Self>, live: bool) -> String {
        let layers = parts(
            &self.layers,
            old.map(|o| &o.layers[..]),
            |l: &Layer, old| l.since(old, live),
        );
        with_list(&self.head, old.map(|o| &*o.head), "layers", layers)
    }
}

impl Layer {
    fn since(&self, old: Option<&Self>, live: bool) -> String {
        let keys = parts(&self.keys, old.map(|o| &o.keys[..]), |k: &Key, old| {
            k.since(old, live)
        });
        with_list(&self.head, old.map(|o| &*o.head), "keyframes", keys)
    }
}

impl Key {
    fn since(&self, old: Option<&Self>, live: bool) -> String {
        let elements = parts(
            &self.elements,
            old.map(|o| &o.elements[..]),
            |e: &Element, old| {
                if old.is_some_and(|o| o.text == e.text) && !(live && e.members) {
                    "0".into()
                } else {
                    e.text.clone()
                }
            },
        );
        with_list(&self.head, old.map(|o| &*o.head), "elements", elements)
    }
}

/// Each of `new` for an engine that has `old`, and whether all are the same.
fn parts<T>(
    new: &[T],
    old: Option<&[T]>,
    since: impl Fn(&T, Option<&T>) -> String,
) -> (Vec<String>, bool) {
    let list: Vec<String> = new
        .iter()
        .enumerate()
        .map(|(i, n)| since(n, old.and_then(|o| o.get(i))))
        .collect();
    let same = old.is_some_and(|o| o.len() == new.len()) && list.iter().all(|p| p == "0");
    (list, same)
}

/// The object `head` with its list `name` put back, or `0` when both are as they were.
fn with_list(head: &str, old: Option<&str>, name: &str, list: (Vec<String>, bool)) -> String {
    let (list, same) = list;
    if same && old == Some(head) {
        return "0".into();
    }
    // (A head is never an empty object.)
    let open = head.strip_suffix('}').unwrap_or(head);
    format!("{open},\"{name}\":[{}]}}", list.join(","))
}

/// The symbols a symbol file's timeline shows.
fn shown(s: &SymbolFile) -> Vec<String> {
    fn add(e: &PageElement, out: &mut Vec<String>) {
        match e {
            PageElement::SymbolInstance(i) => {
                if let Some(n) = &i.library_item_name
                    && !out.contains(n)
                {
                    out.push(n.clone());
                }
            }
            PageElement::Group(g) => {
                (g.members.iter().flat_map(|l| l.iter())).for_each(|m| add(m, out));
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for l in s.item.timeline().iter().flat_map(|t| t.layers.iter()) {
        for f in l
            .iter()
            .flat_map(|l| l.frames.iter())
            .flat_map(|l| l.iter())
        {
            (f.elements.iter().flat_map(|l| l.iter())).for_each(|e| add(e, &mut out));
        }
    }
    out
}

impl Known {
    /// The symbols whose snapshot can differ from when [`Self::built`] was last called
    /// (`None`: any): the ones changed and those that show one, at any depth.
    fn stale(&mut self, doc: &Document, fonts: Option<&Arc<FontDb>>) -> Option<HashSet<String>> {
        if !self.rest.as_ref().is_some_and(|r| r.holds(doc, fonts)) {
            return None;
        }
        let name = |s: &Shared<SymbolFile>| s.item.name.clone().unwrap_or_default();
        let mut stale = HashSet::new();
        for (path, s) in &doc.symbols {
            match self.symbols.get(path) {
                Some(old) if Shared::same(old, s) => {}
                old => stale.extend(old.map(name).into_iter().chain([name(s)])),
            }
        }
        for (path, old) in &self.symbols {
            if !doc.symbols.contains_key(path) {
                stale.insert(name(old));
            }
        }
        if stale.is_empty() || self.timelines.is_empty() {
            return Some(stale);
        }
        self.uses.retain(|path, _| doc.symbols.contains_key(path));
        for (path, s) in &doc.symbols {
            if !(self.uses.get(path)).is_some_and(|(of, _)| Shared::same(of, s)) {
                self.uses.insert(path.clone(), (s.clone(), shown(s)));
            }
        }
        loop {
            let before = stale.len();
            for (s, uses) in self.uses.values() {
                if uses.iter().any(|u| stale.contains(u)) {
                    stale.insert(name(s));
                }
            }
            if stale.len() == before {
                return Some(stale);
            }
        }
    }

    /// The timelines kept are of `doc` as it is now.
    fn built(&mut self, doc: &Document, fonts: Option<&Arc<FontDb>>, same_rest: bool) {
        self.symbols = doc.symbols.clone();
        if !same_rest {
            self.rest = Some(Rest::of(doc, fonts));
        }
    }

    /// The document for an engine that has this much of it, as JSON: `document` (its own
    /// values), `timelines` (the scenes; see [`Sent::since`]) and `items`, each its name when
    /// nothing about it differs, else `{ name, item, timeline }`: `item` its values (absent:
    /// as they were), `timeline` absent for an item without one, `0` as it was, `1` to be
    /// asked for when a script wants it, else the timeline.
    pub fn since(
        &mut self,
        doc: &Document,
        name: &str,
        id: usize,
        at: (&TimelineRef, usize),
        fonts: Option<&Arc<FontDb>>,
    ) -> String {
        let edited = match at.0 {
            TimelineRef::Symbol(n) => Some(n.clone()),
            TimelineRef::Scene(_) => None,
        };
        let place = (at.1, edited);
        let (moved, entered) = match &self.place {
            Some((scene, symbol)) => ((*scene, symbol) != (place.0, &place.1), symbol != &place.1),
            None => (true, true),
        };
        let stale = self.stale(doc, fonts);
        // A symbol entered or left: its objects are made again, in the other way.
        let mut reset: Vec<String> = Vec::new();
        if entered {
            reset.extend(self.place.take().and_then(|p| p.1));
            reset.extend(place.1.clone());
            for n in &reset {
                self.timelines.remove(n);
            }
        }
        let (head, scenes, items) = snapshot::with_fonts(fonts.cloned(), || {
            (
                snapshot::own_values(doc, name, id),
                snapshot::scenes(doc),
                snapshot::items(doc, false),
            )
        });

        // Items come and go: elements of those are linked again.
        let had: HashMap<String, String> = std::mem::take(&mut self.items);
        let names: Vec<String> = items
            .iter()
            .map(|i| i["name"].as_str().unwrap_or("").to_owned())
            .collect();
        let mut count: HashMap<&str, usize> = HashMap::new();
        for n in &names {
            *count.entry(n).or_default() += 1;
        }
        let other: HashSet<&str> = (names.iter().map(String::as_str))
            .filter(|n| !had.contains_key(*n))
            .chain(
                had.keys()
                    .map(String::as_str)
                    .filter(|n| !count.contains_key(n)),
            )
            .collect();
        let linked = |s: &Sent| !other.iter().any(|n| s.uses.contains(*n));

        // Scenes: objects kept by place, unless another scene or a symbol is now edited.
        let scenes: Vec<Sent> = scenes.into_iter().map(Sent::new).collect();
        let keep = !moved && scenes.len() == self.scenes.len();
        let scene_list: Vec<String> = scenes
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let live = place.1.is_none() && i == place.0;
                s.since(self.scenes.get(i).filter(|_| keep && linked(s)), live)
            })
            .collect();
        self.scenes = scenes;

        let mut kept = HashMap::new();
        let mut item_list = Vec::new();
        for (item, n) in items.iter().zip(&names) {
            // (Two items of one name share an object: all of it each time.)
            let once = count[n.as_str()] == 1;
            let text = item.to_string();
            let own = !once || had.get(n) != Some(&text);
            let timeline = match item.get("timeline") {
                None => None,
                Some(_) => {
                    let old = self.timelines.remove(n).filter(|_| once);
                    let live = place.1.as_ref() == Some(n);
                    let current = stale.as_ref().is_some_and(|s| !s.contains(n));
                    Some(match old {
                        Some(old) if current && linked(&old) => {
                            let text = if live {
                                old.since(Some(&old), true)
                            } else {
                                "0".into()
                            };
                            kept.insert(n.clone(), old);
                            text
                        }
                        old if live || old.is_some() => match Self::timeline(doc, n, fonts) {
                            Some(new) => {
                                let text = new.since(old.as_ref().filter(|_| linked(&new)), live);
                                kept.insert(n.clone(), new);
                                text
                            }
                            None => "1".into(),
                        },
                        _ => {
                            // The engine has nothing of it: it is told so when it had, or
                            // when its object is made.
                            (if own || reset.contains(n) { "1" } else { "0" }).into()
                        }
                    })
                }
            };
            item_list.push(match (own, timeline.as_deref()) {
                (false, None | Some("0")) => json!(n).to_string(),
                (own, t) => {
                    let mut s = format!("{{\"name\":{}", json!(n));
                    if own {
                        s.push_str(&format!(",\"item\":{text}"));
                    }
                    if let Some(t) = t {
                        s.push_str(&format!(",\"timeline\":{t}"));
                    }
                    s + "}"
                }
            });
            self.items.insert(n.clone(), text);
        }
        self.timelines = kept;
        self.place = Some(place);
        self.built(doc, fonts, stale.is_some());
        format!(
            "{{\"document\":{head},\"timelines\":[{}],\"items\":[{}]}}",
            scene_list.join(","),
            item_list.join(",")
        )
    }

    fn timeline(doc: &Document, name: &str, fonts: Option<&Arc<FontDb>>) -> Option<Sent> {
        snapshot::with_fonts(fonts.cloned(), || snapshot::symbol_timeline(doc, name)).map(Sent::new)
    }

    /// Symbol `name`'s timeline, which the engine doesn't have and will keep (JSON).
    pub fn ask(
        &mut self,
        doc: &Document,
        name: &str,
        fonts: Option<&Arc<FontDb>>,
    ) -> Option<String> {
        let new = Self::timeline(doc, name, fonts)?;
        let text = new.since(None, false);
        // (The document is as it was at the last refresh: each edit is followed by one.)
        self.timelines.insert(name.to_owned(), new);
        Some(text)
    }
}
