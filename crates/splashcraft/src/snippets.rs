//! The Code Snippets panel (Window ▸ Code Snippets): legacy 5.5's snippets by category, added to
//! the current frame as legacy 5.5's panel adds them (the JSFL `fl.runScript(…CodeSnippets.jsfl,
//! "addSnippetToFrame", …)`, built into SplashCraft's JSFL), or copied to the clipboard.
//!
//! The snippets are legacy 5.5's: SplashCraft reads `CodeSnippets/CodeSnippets.xml` from its
//! settings folder, where a user with legacy 5.5 can copy theirs (legacy 5.5 keeps it in the user's
//! `Configuration/CodeSnippets` folder).
//!
//! The Options menu is legacy 5.5's: Create New Code Snippet (into a "Custom" category made first
//! in the list), Edit Code Snippets XML, Delete Code Snippet (a snippet or a whole category,
//! confirmed), Refresh, Reset to Default XML, Show All Warning Dialogs, Import Code Snippets XML
//! (its categories appended, never merged) and Export Code Snippets XML (the file copied as it is),
//! Help. A change rewrites the whole file as legacy 5.5 does ([`write`]).

use crate::modal::DialogButton as _;
use ide_xfl::xml::{Element, Node};
use std::path::PathBuf;

/// One snippet.
#[derive(Debug, Clone, PartialEq)]
pub struct Snippet {
    pub title: String,
    pub description: String,
    pub requires_symbol: bool,
    pub code: String,
    pub min_as: Option<u32>,
    pub max_as: Option<u32>,
    /// Where it is in the file: element indices from `<snippets>` down.
    pub path: Vec<usize>,
}

impl Snippet {
    /// The snippet as the panel hands it to `addSnippetToFrame`.
    pub fn xml(&self) -> String {
        let esc = |t: &str| {
            t.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        };
        format!(
            "<snippet isBranch=\"false\"><title>{}</title><requiresSymbol>{}</requiresSymbol><code><![CDATA[{}]]></code></snippet>",
            esc(&self.title),
            self.requires_symbol,
            self.code.replace("]]>", "]]]]><![CDATA[>")
        )
    }

    /// Whether a document with ActionScript `v` can take it.
    pub fn fits(&self, v: u32) -> bool {
        self.min_as.is_none_or(|m| v >= m) && self.max_as.is_none_or(|m| v <= m)
    }
}

/// A category and what is in it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Category {
    pub title: String,
    pub description: String,
    /// `expanded="true"`: shown open at first.
    pub expanded: bool,
    pub categories: Vec<Category>,
    pub snippets: Vec<Snippet>,
    /// Where it is in the file, as [`Snippet::path`].
    pub path: Vec<usize>,
}

/// Where the snippets file is.
pub fn path() -> Option<PathBuf> {
    std::env::var_os("SPLASHCRAFT_CODE_SNIPPETS")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| crate::extlib::settings_dir("CodeSnippets").map(|d| d.join("CodeSnippets.xml")))
}

/// What Reset to Default XML puts back: `CodeSnippets.default.xml` beside the file, saved before
/// the panel first changes it (or legacy 5.5's own default, its `First
/// Run/CodeSnippets/CodeSnippets.xml`, copied there).
pub fn default_path() -> Option<PathBuf> {
    path().map(|p| p.with_file_name("CodeSnippets.default.xml"))
}

fn text(e: &Element, name: &str) -> String {
    e.child(name).map(|c| c.text()).unwrap_or_default()
}

/// The `<snippets>` element (the root itself when it has none).
fn snippets_of(root: &Element) -> &Element {
    root.child("snippets").unwrap_or(root)
}

fn snippets_mut(root: &mut Element) -> &mut Element {
    if root.child("snippets").is_none() {
        if root.name == "snippets" {
            return root;
        }
        root.children.push(Node::Element(Element::new("snippets")));
    }
    root.children
        .iter_mut()
        .find_map(|n| match n {
            Node::Element(e) if e.name == "snippets" => Some(e),
            _ => None,
        })
        .unwrap()
}

/// The `i`th element child.
fn nth_mut(e: &mut Element, i: usize) -> Option<&mut Element> {
    e.children
        .iter_mut()
        .filter_map(|n| match n {
            Node::Element(e) => Some(e),
            _ => None,
        })
        .nth(i)
}

/// The categories of a parsed file.
pub fn categories(root: &Element) -> Vec<Category> {
    fn category(e: &Element, path: Vec<usize>) -> Category {
        let mut c = Category {
            title: e.attr("title").unwrap_or("").to_owned(),
            description: e.attr("description").unwrap_or("").to_owned(),
            expanded: e.attr("expanded") == Some("true"),
            path: path.clone(),
            ..Default::default()
        };
        for (i, k) in e.elements().enumerate() {
            let mut p = path.clone();
            p.push(i);
            match k.name.as_str() {
                "category" => c.categories.push(category(k, p)),
                "snippet" => c.snippets.push(Snippet {
                    title: text(k, "title").trim().to_owned(),
                    description: text(k, "description").trim().to_owned(),
                    requires_symbol: text(k, "requiresSymbol").trim() == "true",
                    code: text(k, "code"),
                    min_as: text(k, "minASVersion").trim().parse().ok(),
                    max_as: text(k, "maxASVersion").trim().parse().ok(),
                    path: p,
                }),
                _ => {}
            }
        }
        c
    }
    snippets_of(root)
        .elements()
        .enumerate()
        .filter(|(_, e)| e.name == "category")
        .map(|(i, e)| category(e, vec![i]))
        .collect()
}

/// Reads a CodeSnippets.xml.
#[cfg(test)]
pub fn parse(bytes: &[u8]) -> Result<Vec<Category>, String> {
    Ok(categories(&ide_xfl::xml::parse(bytes)?))
}

/// The file as legacy 5.5's panel rewrites it after a change: a `UTF-8` declaration and no
/// byte-order mark, `<snippets>` and the comment before it at the left, two spaces an indent below,
/// every attribute on the element's line, empty elements as `<x/>`, text without the spaces it
/// began or ended with, a snippet's code in CDATA without the spaces and tabs it ended with, and no
/// newline at the end.
pub fn write(root: &Element) -> Vec<u8> {
    fn el(e: &Element, depth: usize, kids_at: usize, o: &mut String) {
        use ide_xfl::xml::{escape_attr, escape_text};
        o.push_str(&"  ".repeat(depth));
        o.push('<');
        o.push_str(&e.name);
        for (k, v) in &e.attrs {
            o.push(' ');
            o.push_str(k);
            o.push_str("=\"");
            escape_attr(v, o);
            o.push('"');
        }
        let blank = |t: &str| t.trim().is_empty();
        let kids: Vec<&Node> = e
            .children
            .iter()
            .filter(|n| !matches!(n, Node::Text(t) if blank(t)) && !matches!(n, Node::Pi(_)))
            .collect();
        if kids.is_empty() {
            o.push_str("/>");
            return;
        }
        o.push('>');
        if kids
            .iter()
            .all(|n| matches!(n, Node::Text(_) | Node::CData(_)))
        {
            for n in kids {
                match n {
                    Node::Text(t) => escape_text(t.trim(), o),
                    Node::CData(t) => {
                        o.push_str("<![CDATA[");
                        o.push_str(t.trim_end_matches([' ', '\t']));
                        o.push_str("]]>");
                    }
                    _ => {}
                }
            }
        } else {
            for n in kids {
                o.push('\n');
                match n {
                    Node::Element(c) => el(c, kids_at, kids_at + 1, o),
                    Node::Comment(c) => {
                        o.push_str("<!--");
                        o.push_str(c);
                        o.push_str("-->");
                    }
                    Node::Text(t) => {
                        o.push_str(&"  ".repeat(kids_at));
                        escape_text(t.trim(), o);
                    }
                    Node::CData(t) => {
                        o.push_str(&"  ".repeat(kids_at));
                        o.push_str("<![CDATA[");
                        o.push_str(t.trim_end_matches([' ', '\t']));
                        o.push_str("]]>");
                    }
                    Node::Pi(_) => {}
                }
            }
            o.push('\n');
            o.push_str(&"  ".repeat(depth));
        }
        o.push_str("</");
        o.push_str(&e.name);
        o.push('>');
    }
    let mut o = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    // The root's children (the comment and `<snippets>`) at the left; categories below.
    el(root, 0, 0, &mut o);
    o.into_bytes()
}

/// A file with no snippets.
pub fn empty() -> Element {
    let mut root = Element::new("CodeSnippets");
    root.children.push(Node::Element(Element::new("snippets")));
    root
}

/// Create New Code Snippet: the snippet added at the end of the "Custom" category, which is made
/// first in the list if there is none; returns the snippet's path (legacy 5.5's `CUSTOM_TITLE`,
/// `CUSTOM_DESC`). `requires_symbol` is the dialog's "Automatically replace instance_name_here"
/// box.
pub fn add_custom(
    root: &mut Element,
    title: &str,
    description: &str,
    code: &str,
    requires_symbol: bool,
) -> Vec<usize> {
    let sn = snippets_mut(root);
    let at = sn.children.iter().position(|n| {
        matches!(n, Node::Element(e) if e.name == "category" && e.attr("title") == Some("Custom"))
    });
    let at = at.unwrap_or_else(|| {
        let mut c = Element::new("category");
        for (k, v) in [
            ("title", "Custom"),
            ("isBranch", "true"),
            ("expanded", "true"),
            ("description", "Custom code snippets."),
        ] {
            c.set_attr(k, v);
        }
        let first = sn
            .children
            .iter()
            .position(|n| matches!(n, Node::Element(_)))
            .unwrap_or(sn.children.len());
        sn.children.insert(first, Node::Element(c));
        first
    });
    let nth = |l: &[Node]| l.iter().filter(|n| matches!(n, Node::Element(_))).count();
    let top = nth(&sn.children[..at]);
    let Node::Element(cat) = &mut sn.children[at] else {
        return Vec::new();
    };
    let field = |name: &str, t: &str| {
        let mut e = Element::new(name);
        e.children.push(Node::Text(t.to_owned()));
        Node::Element(e)
    };
    let mut s = Element::new("snippet");
    s.set_attr("isBranch", "false");
    s.children.push(field("title", title));
    s.children.push(field("description", description));
    s.children.push(field(
        "requiresSymbol",
        if requires_symbol { "true" } else { "false" },
    ));
    let mut c = Element::new("code");
    c.children.push(Node::CData(format!("\n{code}\n")));
    s.children.push(Node::Element(c));
    cat.children.push(Node::Element(s));
    vec![top, nth(&cat.children) - 1]
}

/// Delete Code Snippet: the snippet or category at `path` (and all in it).
pub fn remove(root: &mut Element, path: &[usize]) -> bool {
    let Some((last, up)) = path.split_last() else {
        return false;
    };
    let mut e = snippets_mut(root);
    for &i in up {
        match nth_mut(e, i) {
            Some(c) => e = c,
            None => return false,
        }
    }
    let Some(k) = e
        .children
        .iter()
        .enumerate()
        .filter(|(_, n)| matches!(n, Node::Element(_)))
        .map(|(k, _)| k)
        .nth(*last)
    else {
        return false;
    };
    e.children.remove(k);
    true
}

/// Import Code Snippets XML: everything in the file's `<snippets>` appended, a category already
/// there not merged (it shows twice, as in legacy 5.5).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn import(root: &mut Element, bytes: &[u8]) -> Result<(), String> {
    let x = ide_xfl::xml::parse(bytes).map_err(|_| MALFORMED.to_owned())?;
    if x.name != "CodeSnippets" && x.name != "snippets" {
        return Err(MALFORMED.into());
    }
    let add: Vec<Node> = snippets_of(&x)
        .elements()
        .filter(|e| e.name == "category" || e.name == "snippet")
        .cloned()
        .map(Node::Element)
        .collect();
    snippets_mut(root).children.extend(add);
    Ok(())
}

/// Legacy 5.5's messages (its `CodeSnippetsStrings.xml`).
const MALFORMED: &str = "Could not load XML. Please verify XML is correctly formatted and does not contain special characters.";
const EXPORT_FAILED: &str = "Could not save XML file.";
const SELECT_SNIPPET: &str = "Please select a code snippet first.";
const CONFIRM_RESET: &str = "Are you sure you want to reset to the default code snippets xml file? You will lose any custom code snippets.";

/// What the panel asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum SnippetAct {
    Add(Snippet),
    /// Edit Code Snippets XML: this file in the script editor.
    Edit(PathBuf),
    /// Import Code Snippets XML: a file to choose.
    Import,
    /// Export Code Snippets XML: where to save a copy of this file.
    Export(PathBuf),
    Help,
}

/// Create New Code Snippet's fields.
#[derive(Default)]
struct Form {
    title: String,
    description: String,
    code: String,
    replace: bool,
}

#[derive(Default)]
pub struct SnippetsPanel {
    /// The file as read: its tree, or why there is none (`true`: it doesn't exist).
    loaded: Option<Result<Element, (String, bool)>>,
    /// The file's time and length when it was read (`None` inside: there was none), to see
    /// that it was changed elsewhere, in the script editor or another program.
    stamp: Option<Option<(std::time::SystemTime, u64)>>,
    /// The file, if not the settings folder's.
    file: Option<PathBuf>,
    cats: Vec<Category>,
    /// The selected row: a snippet's or a category's path.
    selected: Option<Vec<usize>>,
    form: Option<Form>,
    /// Delete Code Snippet's confirmation: the row and its name.
    confirm_delete: Option<(Vec<usize>, String)>,
    confirm_reset: bool,
    alert: Option<String>,
    /// The pop-up beside a snippet row (its ⓘ and {} icons): the snippet, `true` for its code
    /// (else its description), where it opens, and the pass it opened in.
    preview: Option<(Vec<usize>, bool, egui::Pos2, u64)>,
}

impl SnippetsPanel {
    fn file(&self) -> Option<PathBuf> {
        self.file.clone().or_else(path)
    }

    fn stamp(&self) -> Option<(std::time::SystemTime, u64)> {
        let m = std::fs::metadata(self.file()?).ok()?;
        Some((m.modified().ok()?, m.len()))
    }

    /// Reads the file again if it was changed since.
    fn refresh(&mut self) {
        if self.stamp.is_some_and(|s| s != self.stamp()) {
            self.load();
        }
    }

    /// The names of a row and the categories it is in, and whether it is a snippet.
    fn names(&self, path: &[usize]) -> Option<(Vec<String>, bool)> {
        let mut l = Vec::new();
        let mut snippet = false;
        for n in 1..=path.len() {
            match self.find(&path[..n])? {
                Ok(s) => {
                    l.push(s.title.clone());
                    snippet = true;
                }
                Err(c) => l.push(c.title.clone()),
            }
        }
        Some((l, snippet))
    }

    /// The file's tree is now `r`: the rows selected, shown or about to be deleted are found
    /// again by their names.
    fn set(&mut self, r: Result<Element, (String, bool)>) {
        let name = |p: &SnippetsPanel, x: Option<&Vec<usize>>| x.and_then(|x| p.names(x));
        let sel = name(self, self.selected.as_ref());
        let del = name(self, self.confirm_delete.as_ref().map(|d| &d.0));
        let shown = name(self, self.preview.as_ref().map(|d| &d.0));
        let was = self.selected.take();
        let del_was = self.confirm_delete.take();
        let shown_was = self.preview.take();
        self.cats = r.as_ref().map(categories).unwrap_or_default();
        self.loaded = Some(r);
        let again = |p: &SnippetsPanel, old: &[usize], n: Option<(Vec<String>, bool)>| {
            let n = n?;
            // In the same place, else the first one so named.
            if p.names(old).as_ref() == Some(&n) {
                return Some(old.to_vec());
            }
            fn all(c: &Category, out: &mut Vec<Vec<usize>>) {
                out.push(c.path.clone());
                out.extend(c.snippets.iter().map(|s| s.path.clone()));
                for k in &c.categories {
                    all(k, out);
                }
            }
            let mut rows = Vec::new();
            for c in &p.cats {
                all(c, &mut rows);
            }
            rows.into_iter().find(|r| p.names(r).as_ref() == Some(&n))
        };
        self.selected = was.and_then(|p| again(self, &p, sel));
        self.confirm_delete = del_was.and_then(|(p, n)| Some((again(self, &p, del)?, n)));
        self.preview =
            shown_was.and_then(|(p, c, at, n)| Some((again(self, &p, shown)?, c, at, n)));
    }

    fn load(&mut self) {
        self.stamp = Some(self.stamp());
        let r = match self.file() {
            None => Err(("No settings folder.".to_owned(), false)),
            Some(p) => match std::fs::read(&p) {
                Err(_) => Err((
                    format!(
                        "No code snippets: copy legacy 5.5's CodeSnippets.xml (from its \
                         Configuration/CodeSnippets folder) to {}.",
                        p.display()
                    ),
                    true,
                )),
                Ok(b) => ide_xfl::xml::parse(&b).map_err(|_| (MALFORMED.to_owned(), false)),
            },
        };
        self.set(r);
    }

    /// Changes the file with `f` and writes it, keeping the first version as the default.
    /// What was changed in the file elsewhere stays.
    fn change(&mut self, f: impl FnOnce(&mut Element) -> Result<(), String>) {
        if self.loaded.is_none() {
            self.load();
        }
        self.refresh();
        let Some(p) = self.file() else {
            self.alert = Some(EXPORT_FAILED.into());
            return;
        };
        let mut root = match &self.loaded {
            Some(Ok(r)) => r.clone(),
            Some(Err((_, true))) => empty(),
            _ => {
                self.alert = Some(MALFORMED.into());
                return;
            }
        };
        if let Err(e) = f(&mut root) {
            self.alert = Some(e);
            return;
        }
        let d = p.with_file_name("CodeSnippets.default.xml");
        if p.exists() && !d.exists() {
            let _ = std::fs::copy(&p, d);
        }
        let ok = p
            .parent()
            .is_none_or(|d| std::fs::create_dir_all(d).is_ok())
            && crate::write_file(&p, write(&root)).is_ok();
        if !ok {
            self.alert = Some(EXPORT_FAILED.into());
        }
        self.stamp = Some(self.stamp());
        self.set(Ok(root));
    }

    /// Import Code Snippets XML's file.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn import_file(&mut self, bytes: &[u8]) {
        self.change(|r| import(r, bytes));
    }

    /// Export Code Snippets XML's file: the snippets file copied.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn export_file(&mut self, to: &std::path::Path) {
        let ok = path()
            .and_then(|p| std::fs::read(p).ok())
            .is_some_and(|b| crate::write_file(to, &b).is_ok());
        if !ok {
            self.alert = Some(EXPORT_FAILED.into());
        }
    }

    fn find(&self, path: &[usize]) -> Option<Result<&Snippet, &Category>> {
        fn go<'a>(c: &'a Category, path: &[usize]) -> Option<Result<&'a Snippet, &'a Category>> {
            if c.path == path {
                return Some(Err(c));
            }
            c.snippets
                .iter()
                .find(|s| s.path == path)
                .map(Ok)
                .or_else(|| c.categories.iter().find_map(|k| go(k, path)))
        }
        self.cats.iter().find_map(|c| go(c, path))
    }

    fn selected_snippet(&self) -> Option<&Snippet> {
        self.find(self.selected.as_deref()?)?.ok()
    }

    fn tree(&mut self, ui: &mut egui::Ui, c: &Category, v: u32, out: &mut Option<SnippetAct>) {
        let id = ui.make_persistent_id(("snippet-category", &c.path, &c.title));
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, c.expanded)
            .show_header(ui, |ui| {
                let on = self.selected.as_deref() == Some(&c.path[..]);
                let r = ui.selectable_label(on, &c.title);
                let r = if c.description.is_empty() {
                    r
                } else {
                    r.on_hover_text(&c.description)
                };
                if r.clicked() {
                    self.selected = Some(c.path.clone());
                }
            })
            .body(|ui| {
                for sub in &c.categories {
                    self.tree(ui, sub, v, out);
                }
                for s in &c.snippets {
                    let on = self.selected.as_ref() == Some(&s.path);
                    let label = if s.fits(v) {
                        egui::RichText::new(&s.title)
                    } else {
                        egui::RichText::new(&s.title).weak()
                    };
                    // No tooltip: legacy 5.5 shows the description and the code from the selected
                    // row's ⓘ and {} icons.
                    let r = ui.add(egui::Button::selectable(on, label));
                    if r.clicked() {
                        self.selected = Some(s.path.clone());
                    }
                    let row =
                        egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), r.rect.y_range());
                    let open = self.preview.as_ref().is_some_and(|p| p.0 == s.path);
                    if on && (open || ui.rect_contains_pointer(row)) {
                        let code = self.preview.as_ref().filter(|_| open).map(|p| p.1);
                        if let Some(code) = self.row_icons(ui, row, code) {
                            let pass = ui.ctx().cumulative_pass_nr();
                            self.preview = Some((s.path.clone(), code, row.right_top(), pass));
                        }
                    }
                    if r.double_clicked() && s.fits(v) {
                        *out = Some(SnippetAct::Add(s.clone()));
                    }
                }
            });
    }

    /// The selected row's ⓘ (Show description) and {} (Show code) icons at its right end;
    /// `shown` the pop-up's page. Returns the page clicked.
    fn row_icons(&self, ui: &mut egui::Ui, row: egui::Rect, shown: Option<bool>) -> Option<bool> {
        let size = egui::vec2(20.0, row.height().max(18.0));
        let code_at =
            egui::Rect::from_min_size(row.right_top() - egui::vec2(size.x + 4.0, 0.0), size);
        let info_at = code_at.translate(egui::vec2(-size.x - 2.0, 0.0));
        let mut out = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(info_at), |ui| {
            let r = crate::icons::small_button(
                ui,
                crate::icons::Icon::PanelInfo,
                shown == Some(false),
                true,
            )
            .on_hover_text("Show description");
            if r.clicked() {
                out = Some(false);
            }
        });
        let r = ui
            .put(
                code_at,
                egui::Button::new(egui::RichText::new("{}").monospace())
                    .frame(false)
                    .selected(shown == Some(true)),
            )
            .on_hover_text("Show code");
        if r.clicked() {
            out = Some(true);
        }
        out
    }

    /// The pop-up the row icons open, beside the row: its own ⓘ and {} toggles, then the
    /// description, or the code and Insert. A click elsewhere or Escape closes it.
    fn preview_popup(&mut self, ctx: &egui::Context, v: u32, out: &mut Option<SnippetAct>) {
        let Some((path, code, at, opened)) = self.preview.clone() else {
            return;
        };
        let found = self.find(&path).map(|f| f.cloned());
        let Some(Ok(sn)) = found.filter(|_| self.selected.as_ref() == Some(&path)) else {
            self.preview = None;
            return;
        };
        let mut page = code;
        let mut close = false;
        let area = egui::Area::new(egui::Id::new("snippet preview"))
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(320.0);
                    ui.horizontal(|ui| {
                        if crate::icons::small_button(
                            ui,
                            crate::icons::Icon::PanelInfo,
                            !page,
                            true,
                        )
                        .on_hover_text("Show description")
                        .clicked()
                        {
                            page = false;
                        }
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new("{}").monospace())
                                    .frame(false)
                                    .selected(page),
                            )
                            .on_hover_text("Show code")
                            .clicked()
                        {
                            page = true;
                        }
                    });
                    let mut text = if page {
                        sn.code.as_str()
                    } else {
                        sn.description.as_str()
                    };
                    let mut edit = egui::TextEdit::multiline(&mut text)
                        .desired_width(f32::INFINITY)
                        .desired_rows(10);
                    if page {
                        edit = edit.code_editor();
                    }
                    egui::ScrollArea::vertical()
                        .max_height(180.0)
                        .show(ui, |ui| {
                            ui.add(edit);
                        });
                    if page {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(sn.fits(v), egui::Button::new("Insert"))
                                .clicked()
                            {
                                *out = Some(SnippetAct::Add(sn.clone()));
                                close = true;
                            }
                        });
                    }
                });
            });
        let elsewhere = ctx.cumulative_pass_nr() > opened
            && area.response.clicked_elsewhere()
            && !ctx.input(|i| {
                i.pointer.interact_pos().is_some_and(|p| {
                    p.y >= at.y && p.y <= at.y + 20.0 && p.x <= at.x && p.x >= at.x - 48.0
                })
            });
        if close || elsewhere || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.preview = None;
        } else if let Some(p) = &mut self.preview {
            p.1 = page;
        }
    }

    /// The Options menu (legacy 5.5's order).
    fn options(&mut self, ui: &mut egui::Ui, out: &mut Option<SnippetAct>) {
        if ui.button("Create New Code Snippet").clicked() {
            self.form = Some(Form::default());
        }
        if ui.button("Edit Code Snippets XML").clicked()
            && let Some(p) = path()
        {
            if !p.exists() {
                let _ = p.parent().map(std::fs::create_dir_all);
                let _ = crate::write_file(&p, write(&empty()));
            }
            *out = Some(SnippetAct::Edit(p));
        }
        let sel = self
            .selected
            .clone()
            .and_then(|p| self.find(&p).map(|f| (p, f)))
            .map(|(p, f)| match f {
                Ok(s) => (p, s.title.clone()),
                Err(c) => (p, c.title.clone()),
            });
        if ui
            .add_enabled(sel.is_some(), egui::Button::new("Delete Code Snippet"))
            .clicked()
        {
            self.confirm_delete = sel;
        }
        if ui.button("Refresh").clicked() {
            self.load();
        }
        if ui
            .add_enabled(
                default_path().is_some_and(|d| d.exists()),
                egui::Button::new("Reset to Default XML"),
            )
            .on_disabled_hover_text("No default: CodeSnippets.default.xml in the snippets folder.")
            .clicked()
        {
            self.confirm_reset = true;
        }
        // SplashCraft's Add to Frame has no warnings with "Don't show again" to bring back:
        // greyed rather than a button that does nothing.
        ui.add_enabled(false, egui::Button::new("Show All Warning Dialogs"))
            .on_disabled_hover_text("No warning dialogs have been hidden.");
        ui.separator();
        if ui.button("Import Code Snippets XML").clicked() {
            *out = Some(SnippetAct::Import);
        }
        if ui.button("Export Code Snippets XML").clicked()
            && let Some(p) = path()
        {
            *out = Some(SnippetAct::Export(p));
        }
        ui.separator();
        if ui.button("Help...").clicked() {
            *out = Some(SnippetAct::Help);
        }
    }

    /// The panel (its dialogs: [`Self::dialogs`]).
    pub fn show(&mut self, ui: &mut egui::Ui, as_version: u32) -> Option<SnippetAct> {
        let mut out = None;
        if self.loaded.is_none() {
            self.load();
        }
        self.refresh();
        // The toolbar: Add to current frame, Copy to clipboard, and Options at the right.
        ui.horizontal(|ui| {
            let add = crate::icons::small_button(ui, crate::icons::Icon::ActAdd, false, true)
                .on_hover_text("Add to current frame");
            if add.clicked() {
                match self.selected_snippet() {
                    Some(s) if s.fits(as_version) => out = Some(SnippetAct::Add(s.clone())),
                    Some(_) => {
                        self.alert = Some("Code snippets need an ActionScript 3.0 document.".into())
                    }
                    None => self.alert = Some(SELECT_SNIPPET.into()),
                }
            }
            let copy = crate::icons::small_button(ui, crate::icons::Icon::Clipboard, false, true)
                .on_hover_text("Copy to clipboard");
            if copy.clicked() {
                match self.selected_snippet() {
                    Some(s) => ui.ctx().copy_text(s.code.clone()),
                    None => self.alert = Some(SELECT_SNIPPET.into()),
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                crate::icons::menu_button(ui, crate::icons::Icon::Settings, "Options", |ui| {
                    self.options(ui, &mut out);
                });
            });
        });
        ui.separator();
        match &self.loaded {
            Some(Err((e, _))) => {
                ui.weak(e.clone());
            }
            _ => {
                if as_version < 3 {
                    ui.weak("Code snippets need an ActionScript 3.0 document.");
                }
                let cats = self.cats.clone();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for c in &cats {
                            self.tree(ui, c, as_version, &mut out);
                        }
                    });
                self.preview_popup(ui.ctx(), as_version, &mut out);
            }
        }
        out
    }

    /// A dialog or alert is up.
    pub fn wants_dialog(&self) -> bool {
        self.form.is_some()
            || self.confirm_delete.is_some()
            || self.confirm_reset
            || self.alert.is_some()
    }

    /// The panel's dialogs and alerts. `picked` is the Actions panel's selected code (Create
    /// New Code Snippet's Auto-fill).
    pub fn dialogs(&mut self, ctx: &egui::Context, picked: &str) {
        if self.confirm_delete.is_some() {
            self.refresh();
        }
        let buttons = |ui: &mut egui::Ui| {
            let mut r = (false, false);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                r.1 = ui.button("OK").ok_clicked();
                r.0 = ui.button("Cancel").cancel_clicked();
            });
            r
        };
        if let Some(f) = &mut self.form {
            let mut done = None;
            let m = crate::modal::alert(ctx, "snippet create", |ui| {
                ui.set_width(520.0);
                ui.vertical_centered(|ui| ui.strong("Create New Code Snippet"));
                ui.add_space(6.0);
                egui::Grid::new("snippet create grid")
                    .num_columns(2)
                    .spacing([6.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Title:");
                        ui.add(
                            egui::TextEdit::singleline(&mut f.title).desired_width(f32::INFINITY),
                        );
                        ui.end_row();
                        ui.label("Description:");
                        ui.add(
                            egui::TextEdit::singleline(&mut f.description)
                                .desired_width(f32::INFINITY),
                        );
                        ui.end_row();
                        ui.label("");
                        ui.horizontal(|ui| {
                            ui.label("Use code selected in Actions Panel?");
                            if ui.button("Auto-fill").clicked() {
                                f.code = picked.to_owned();
                            }
                        });
                        ui.end_row();
                        ui.label("Code:");
                        egui::ScrollArea::both()
                            .id_salt("snippet create code")
                            .max_height(110.0)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::multiline(&mut f.code)
                                        .code_editor()
                                        .desired_rows(6)
                                        .desired_width(f32::INFINITY),
                                );
                            });
                        ui.end_row();
                    });
                ui.checkbox(
                    &mut f.replace,
                    "Automatically replace instance_name_here when applying code snippet.",
                );
                ui.add_space(8.0);
                let (cancel, ok) = buttons(ui);
                if cancel {
                    done = Some(false);
                } else if ok {
                    done = Some(true);
                }
            });
            if self.alert.is_none() && (done == Some(false) || (done.is_none() && m.should_close()))
            {
                self.form = None;
            } else if done == Some(true) {
                // Legacy 5.5 asks for each field in turn.
                let missing = [
                    ("Title", f.title.trim().is_empty()),
                    ("Description", f.description.trim().is_empty()),
                    ("Code", f.code.trim().is_empty()),
                ]
                .into_iter()
                .find(|m| m.1);
                if let Some((name, _)) = missing {
                    self.alert = Some(format!("Please enter a value for {name}"));
                } else if let Some(f) = self.form.take() {
                    let mut at = None;
                    self.change(|r| {
                        at = Some(add_custom(r, &f.title, &f.description, &f.code, f.replace));
                        Ok(())
                    });
                    // The new snippet is the one selected.
                    if let Some(p) = at {
                        self.selected = Some(p);
                    }
                }
            }
        }
        if let Some((p, name)) = self.confirm_delete.clone() {
            let mut answer = None;
            let m = crate::modal::alert(ctx, "snippet delete", |ui| {
                ui.set_max_width(380.0);
                ui.label(format!("Are you sure you want to delete '{name}'?"));
                ui.add_space(10.0);
                let (cancel, ok) = buttons(ui);
                if cancel {
                    answer = Some(false);
                } else if ok {
                    answer = Some(true);
                }
            });
            if answer.is_some() || m.should_close() {
                self.confirm_delete = None;
            }
            if answer == Some(true) {
                self.selected = None;
                self.change(|r| {
                    remove(r, &p);
                    Ok(())
                });
            }
        }
        if self.confirm_reset {
            let mut answer = None;
            let m = crate::modal::alert(ctx, "snippet reset", |ui| {
                ui.set_max_width(420.0);
                ui.label(CONFIRM_RESET);
                ui.add_space(10.0);
                let (cancel, ok) = buttons(ui);
                if cancel {
                    answer = Some(false);
                } else if ok {
                    answer = Some(true);
                }
            });
            if answer.is_some() || m.should_close() {
                self.confirm_reset = false;
            }
            if answer == Some(true) {
                let ok = matches!((path(), default_path()), (Some(p), Some(d))
                    if std::fs::copy(&d, &p).is_ok());
                if !ok {
                    self.alert = Some(EXPORT_FAILED.into());
                }
                self.selected = None;
                self.load();
            }
        }
        if let Some(text) = self.alert.clone() {
            let mut done = false;
            let m = crate::modal::alert(ctx, "snippet alert", |ui| {
                ui.set_max_width(380.0);
                ui.label(text);
                ui.add_space(10.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    done = ui.button("OK").only_clicked();
                });
            });
            if done || m.should_close() {
                self.alert = None;
            }
        }
    }
}

/// The JSFL that adds `s` to the current frame, as legacy 5.5's panel runs it.
pub fn script(s: &Snippet) -> String {
    format!(
        "fl.runScript(\"file:///Configuration/CodeSnippets/CodeSnippets.jsfl\", \
         \"addSnippetToFrame\", escape({}), \"\", \"\", \"\", \"false\");",
        crate::jsfl::q(&s.xml())
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_snippets() {
        let x = br#"<?xml version="1.0"?><CodeSnippets><!-- note --><snippets>
<category title="Actions" isBranch="true" description="Common">
  <snippet isBranch="false"><title>Click A</title><description>On click.</description>
    <requiresSymbol>true</requiresSymbol><minASVersion>3</minASVersion>
    <code><![CDATA[
instance_name_here.addEventListener(MouseEvent.CLICK, fl_A);
]]></code></snippet>
  <category title="Inner"><snippet><title>Stop</title><requiresSymbol>false</requiresSymbol><code><![CDATA[stop();]]></code></snippet></category>
</category></snippets></CodeSnippets>"#;
        let c = parse(x).unwrap();
        assert_eq!(c[0].title, "Actions");
        let s = &c[0].snippets[0];
        assert!(s.requires_symbol && s.fits(3) && !s.fits(2));
        assert!(s.code.contains("instance_name_here"));
        assert_eq!(c[0].categories[0].snippets[0].code, "stop();");
        assert!(s.xml().contains("<title>Click A</title>"));
        assert_eq!(c[0].categories[0].snippets[0].path, vec![0, 1, 0]);
    }

    /// A file laid out as legacy 5.5 ships it (tabs, attributes over several lines).
    const SHIPPED: &str = "\u{feff}<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<CodeSnippets>\n<!--\nNote.\n-->\n<snippets>\n  <category title=\"Actions\"\n      isBranch=\"true\" expanded=\"false\"\n      description=\"Common\">\n\t<snippet isBranch=\"false\">\n\t  <title>Go</title>\n\t  <description>Goes.</description>\n\t  <requiresSymbol>true</requiresSymbol>\n\t  <placeholders>\n\t\t<placeholder\n\t\t\ttype=\"stageInstance\"\n\t\t\ttext=\"instance_name_here\" />\n\t  </placeholders>\n\t  <minASVersion>3</minASVersion>\n\t  <code><![CDATA[\ngo();\n\t  ]]></code>\n\t</snippet>\n  </category>\n</snippets>\n</CodeSnippets>\n";

    /// Create New Code Snippet, twice, then Delete, as legacy 5.5 rewrote its file (`Custom` made
    /// first, re-indented, CDATA trimmed).
    #[test]
    fn create_and_delete_as_legacy() {
        let mut root = ide_xfl::xml::parse(SHIPPED.as_bytes()).unwrap();
        add_custom(
            &mut root,
            "ProbeSnip",
            "A probe",
            "instance_name_here.x = 1;",
            true,
        );
        add_custom(&mut root, "Snip2", "Second", "trace(2);", false);
        let out = String::from_utf8(write(&root)).unwrap();
        assert_eq!(
            out,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<CodeSnippets>\n<!--\nNote.\n-->\n<snippets>\n  <category title=\"Custom\" isBranch=\"true\" expanded=\"true\" description=\"Custom code snippets.\">\n    <snippet isBranch=\"false\">\n      <title>ProbeSnip</title>\n      <description>A probe</description>\n      <requiresSymbol>true</requiresSymbol>\n      <code><![CDATA[\ninstance_name_here.x = 1;\n]]></code>\n    </snippet>\n    <snippet isBranch=\"false\">\n      <title>Snip2</title>\n      <description>Second</description>\n      <requiresSymbol>false</requiresSymbol>\n      <code><![CDATA[\ntrace(2);\n]]></code>\n    </snippet>\n  </category>\n  <category title=\"Actions\" isBranch=\"true\" expanded=\"false\" description=\"Common\">\n    <snippet isBranch=\"false\">\n      <title>Go</title>\n      <description>Goes.</description>\n      <requiresSymbol>true</requiresSymbol>\n      <placeholders>\n        <placeholder type=\"stageInstance\" text=\"instance_name_here\"/>\n      </placeholders>\n      <minASVersion>3</minASVersion>\n      <code><![CDATA[\ngo();\n]]></code>\n    </snippet>\n  </category>\n</snippets>\n</CodeSnippets>"
        );
        let c = categories(&root);
        assert_eq!(c[0].snippets[1].path, vec![0, 1]);
        assert!(remove(&mut root, &[0, 1]));
        assert_eq!(categories(&root)[0].snippets.len(), 1);
        // A category goes with everything in it.
        assert!(remove(&mut root, &[0]));
        let c = categories(&root);
        assert_eq!((c.len(), c[0].title.as_str()), (1, "Actions"));
    }

    /// The file edited elsewhere is read again before the panel shows or changes it, and the
    /// selected row is found again by its name.
    #[test]
    fn file_edited_elsewhere() {
        let dir = std::env::temp_dir().join(format!("splashcraft-snippets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("CodeSnippets.xml");
        std::fs::write(&file, SHIPPED).unwrap();
        let mut p = SnippetsPanel {
            file: Some(file.clone()),
            ..Default::default()
        };
        p.load();
        p.selected = Some(vec![0, 0]);
        assert_eq!(p.selected_snippet().unwrap().title, "Go");
        // By hand: a category before it, and other code.
        let by_hand = SHIPPED
            .replace("<snippets>", "<snippets><category title=\"Mine\"/>")
            .replace("go();", "gone();");
        std::fs::write(&file, &by_hand).unwrap();
        p.refresh();
        assert_eq!(p.selected, Some(vec![1, 0]));
        assert!(p.selected_snippet().unwrap().code.contains("gone();"));
        // A change of the panel's own keeps what was written by hand.
        std::fs::write(&file, by_hand.replace("gone();", "gone(42);")).unwrap();
        p.change(|r| {
            assert_eq!(add_custom(r, "New", "d", "n();", false), [0, 0]);
            Ok(())
        });
        let out = std::fs::read_to_string(&file).unwrap();
        assert!(out.contains("gone(42);") && out.contains("Mine") && out.contains("n();"));
        assert_eq!(p.selected, Some(vec![2, 0]));
        // Gone from the file, it's selected no more; a broken file isn't written over.
        std::fs::write(&file, "<CodeSnippets>").unwrap();
        p.refresh();
        assert_eq!(p.selected, None);
        p.change(|_| Ok(()));
        assert_eq!(p.alert.as_deref(), Some(MALFORMED));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "<CodeSnippets>");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The words the panel paints, with `hover` the pointer there.
    fn painted(p: &mut SnippetsPanel, hover: Option<egui::Pos2>) -> Vec<(egui::Rect, String)> {
        let ctx = egui::Context::default();
        let mut out = Vec::new();
        for _ in 0..3 {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            };
            if let Some(h) = hover {
                input.events.push(egui::Event::PointerMoved(h));
            }
            let mut o = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.set_max_width(300.0);
                    p.show(ui, 3);
                });
            });
            o.textures_delta.clear();
            out = o
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::epaint::Shape::Text(t) => {
                        Some((t.visual_bounding_rect(), t.galley.text().to_owned()))
                    }
                    _ => None,
                })
                .collect();
        }
        out
    }

    /// No tooltip; the selected row under the pointer shows ⓘ and {}; {} opens the code with
    /// Insert, ⓘ the description without it.
    #[test]
    fn row_preview_as_legacy() {
        let imp = br#"<?xml version="1.0"?><CodeSnippets><snippets><category title="ImpCat" isBranch="true" expanded="true" description="Imported"><snippet isBranch="false"><title>ImpSnip</title><description>From import</description><requiresSymbol>false</requiresSymbol><code><![CDATA[trace("imp");]]></code></snippet></category></snippets></CodeSnippets>"#;
        let root = ide_xfl::xml::parse(imp).unwrap();
        let mut p = SnippetsPanel {
            cats: categories(&root),
            loaded: Some(Ok(root)),
            ..Default::default()
        };
        let path = p.cats[0].snippets[0].path.clone();
        let row = painted(&mut p, None)
            .into_iter()
            .find(|w| w.1 == "ImpSnip")
            .unwrap()
            .0;
        let words = |w: &[(egui::Rect, String)]| w.iter().map(|x| x.1.clone()).collect::<Vec<_>>();
        // Not selected: no icons under the pointer.
        assert!(!words(&painted(&mut p, Some(row.center()))).contains(&"{}".to_owned()));
        p.selected = Some(path.clone());
        let w = words(&painted(&mut p, Some(row.center())));
        assert!(w.contains(&"{}".to_owned()), "{w:?}");
        p.preview = Some((path.clone(), true, row.right_top(), 0));
        let w = words(&painted(&mut p, None));
        assert!(
            w.contains(&"trace(\"imp\");".to_owned()) && w.contains(&"Insert".to_owned()),
            "{w:?}"
        );
        p.preview = Some((path, false, row.right_top(), 0));
        let w = words(&painted(&mut p, None));
        assert!(
            w.contains(&"From import".to_owned()) && !w.contains(&"Insert".to_owned()),
            "{w:?}"
        );
    }

    /// Import appends the file's categories, the same one again as a second copy.
    #[test]
    fn import_appends() {
        let mut root = ide_xfl::xml::parse(SHIPPED.as_bytes()).unwrap();
        let imp = br#"<?xml version="1.0"?><CodeSnippets><snippets><category title="ImpCat" isBranch="true" expanded="true" description="Imported"><snippet isBranch="false"><title>ImpSnip</title><description>From import</description><requiresSymbol>false</requiresSymbol><code><![CDATA[trace("imp");]]></code></snippet></category></snippets></CodeSnippets>"#;
        import(&mut root, imp).unwrap();
        import(&mut root, imp).unwrap();
        let t: Vec<_> = categories(&root).into_iter().map(|c| c.title).collect();
        assert_eq!(t, ["Actions", "ImpCat", "ImpCat"]);
        let out = String::from_utf8(write(&root)).unwrap();
        assert!(out.contains("<code><![CDATA[trace(\"imp\");]]></code>"));
        assert_eq!(import(&mut root, b"<CodeSnippets>"), Err(MALFORMED.into()));
        assert_eq!(import(&mut root, b"<other/>"), Err(MALFORMED.into()));
    }
}

#[cfg(test)]
mod legacy_file {
    /// With `SNIPPETS_LEGACY=<dir>` holding legacy 5.5's shipped file (`before.xml`) and its
    /// rewrite after Create New Code Snippet (`after-create.xml`): ours is byte for byte the same
    /// but for the header comment, which legacy 5.5 writes from its own copy.
    #[test]
    fn rewrite_matches_legacy() {
        let Some(d) = std::env::var_os("SNIPPETS_LEGACY") else {
            return;
        };
        let d = std::path::PathBuf::from(d);
        let mut root = ide_xfl::xml::parse(&std::fs::read(d.join("before.xml")).unwrap()).unwrap();
        super::add_custom(
            &mut root,
            "ProbeSnip",
            "A probe",
            "instance_name_here.x = 1;",
            true,
        );
        let ours = String::from_utf8(super::write(&root)).unwrap();
        let theirs = std::fs::read_to_string(d.join("after-create.xml")).unwrap();
        let cut = |s: &str| s[s.find("<snippets>").unwrap()..].to_owned();
        assert_eq!(cut(&ours), cut(&theirs));
        assert_eq!(&ours[..39], &theirs[..39]);
        // Import Code Snippets XML twice (the probe's file), from the shipped file.
        let mut root = ide_xfl::xml::parse(&std::fs::read(d.join("before.xml")).unwrap()).unwrap();
        let imp = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<CodeSnippets>\n<snippets>\n  <category title=\"ImpCat\" isBranch=\"true\" expanded=\"true\" description=\"Imported\">\n    <snippet isBranch=\"false\">\n      <title>ImpSnip</title>\n      <description>From import</description>\n      <requiresSymbol>false</requiresSymbol>\n      <code><![CDATA[trace(\"imp\");]]></code>\n    </snippet>\n  </category>\n</snippets>\n</CodeSnippets>\n";
        super::import(&mut root, imp.as_bytes()).unwrap();
        super::import(&mut root, imp.as_bytes()).unwrap();
        let ours = String::from_utf8(super::write(&root)).unwrap();
        let theirs = std::fs::read_to_string(d.join("after-import.xml")).unwrap();
        assert_eq!(cut(&ours), cut(&theirs));
    }
}
