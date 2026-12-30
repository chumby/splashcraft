//! Help ▸ Manuals (Window ▸ Other Panels ▸ Manuals): the reference manuals (`manuals/` in the repository, compiled in by
//! `build.rs`), a page at a time, with a contents list, Back and Forward, and a search through
//! every page. The pages are drawn by the help window's Markdown renderer ([`crate::help`]).

use std::collections::HashMap;
use std::rc::Rc;

use crate::help::{Block, Clicked, plain, render, slug};

/// The manuals: each one's folder and its pages (file name and text), `index.md` first.
type Texts = &'static [(&'static str, &'static [(&'static str, &'static str)])];
const MANUALS: Texts = include!(concat!(env!("OUT_DIR"), "/manuals.rs"));

/// Below this width the contents list is a menu.
const NARROW: f32 = 560.0;

/// How many of a search's results are listed.
const MOST: usize = 200;

/// A page: its manual and its place there.
type Page = (usize, usize);

/// A page's text without the markup.
struct Section {
    page: Page,
    /// The heading's anchor (empty for the page's top) and text.
    id: String,
    title: String,
    text: String,
}

/// A place in the history: a page and how far it was scrolled.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Place {
    page: Page,
    offset: f32,
}

#[derive(Default)]
pub struct Manuals {
    page: Page,
    /// How far the page is scrolled, and where to scroll it on the next frame.
    offset: f32,
    set_offset: Option<f32>,
    /// A heading to scroll to, for at most so many frames (as the help window's).
    goto: Option<String>,
    goto_frames: u8,
    back: Vec<Place>,
    forward: Vec<Place>,
    search: String,
    /// What `found` was made for.
    searched: String,
    found: Vec<usize>,
    /// The pages read so far.
    pages: HashMap<Page, Rc<Vec<Block>>>,
    /// Every section, once something has been searched for.
    sections: Vec<Section>,
}

impl std::fmt::Debug for Manuals {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Manuals")
            .field("page", &self.page)
            .field("search", &self.search)
            .finish_non_exhaustive()
    }
}

/// The first line's heading.
fn title(md: &str) -> &str {
    let first = md.lines().next().unwrap_or("");
    first.trim_start_matches('#').trim()
}

fn text_of(p: Page) -> &'static str {
    MANUALS
        .get(p.0)
        .and_then(|m| m.1.get(p.1))
        .map_or("", |x| x.1)
}

/// A page's name in lists: its title, the first page's as such.
fn page_title(p: Page) -> &'static str {
    if p.1 == 0 {
        "Introduction"
    } else {
        title(text_of(p))
    }
}

/// How far chapters are indented under their manual's name.
const CHAPTER: f32 = 14.0;

/// Contents moved to the right, long names wrapped.
fn indented(ui: &mut egui::Ui, by: f32, body: impl FnOnce(&mut egui::Ui)) {
    let margin = egui::Margin {
        left: by as i8,
        ..Default::default()
    };
    egui::Frame::new().inner_margin(margin).show(ui, body);
}

/// A manual's name in the contents, in bold. The interface font has no bold face (egui's
/// "strong" is only brighter), so the letters are drawn twice, a little apart.
fn bold_label(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let r = ui.selectable_label(false, egui::RichText::new(text).strong());
    let pad = ui.spacing().button_padding;
    let font = egui::TextStyle::Button.resolve(ui.style());
    let color = ui.visuals().strong_text_color();
    let wrap = r.rect.width() - pad.x * 2.0 + 0.5;
    let letters = ui.painter().layout(text.to_owned(), font, color, wrap);
    let at = egui::pos2(
        r.rect.left() + pad.x + 0.6,
        r.rect.center().y - letters.size().y / 2.0,
    );
    ui.painter().galley(at, letters, color);
    r
}

/// Where link `to` of page `from` leads: a page and an anchor in it. `None` for others' pages.
fn follow(from: Page, to: &str) -> Option<(Page, Option<String>)> {
    let (file, id) = to.split_once('#').map_or((to, None), |(f, i)| (f, Some(i)));
    let id = id.map(str::to_owned);
    if file.is_empty() {
        return Some((from, id));
    }
    // `../as2-classes/array.md`, or a page of the same manual.
    let (manual, name) = match file.strip_prefix("../").and_then(|f| f.split_once('/')) {
        Some((folder, name)) => (MANUALS.iter().position(|m| m.0 == folder)?, name),
        None => (from.0, file),
    };
    let page = MANUALS.get(manual)?.1.iter().position(|p| p.0 == name)?;
    Some(((manual, page), id))
}

/// All the text of blocks, a space between two.
fn words(blocks: &[Block], out: &mut String) {
    for b in blocks {
        match b {
            Block::Heading { spans, .. } | Block::Paragraph(spans) => out.push_str(&plain(spans)),
            Block::Code { text, .. } => out.push_str(text),
            Block::List { items, .. } => items.iter().for_each(|i| words(i, out)),
            Block::Quote(b) => words(b, out),
            Block::Table { head, rows } => {
                for c in head.iter().chain(rows.iter().flatten()) {
                    out.push_str(&plain(c));
                    out.push(' ');
                }
            }
            Block::Rule => {}
        }
        out.push(' ');
    }
}

fn sections() -> Vec<Section> {
    let mut out = Vec::new();
    for (m, manual) in MANUALS.iter().enumerate() {
        for (p, (_, md)) in manual.1.iter().enumerate() {
            let blocks = crate::help::parse(md);
            let mut rest = &blocks[..];
            while !rest.is_empty() {
                let (id, name, body) = match &rest[0] {
                    Block::Heading { id, spans, .. } => (id.clone(), plain(spans), &rest[1..]),
                    _ => (String::new(), String::new(), rest),
                };
                let n = body
                    .iter()
                    .position(|b| matches!(b, Block::Heading { .. }))
                    .unwrap_or(body.len());
                let mut text = String::new();
                words(&body[..n], &mut text);
                out.push(Section {
                    page: (m, p),
                    id,
                    title: name,
                    text: text.split_whitespace().collect::<Vec<_>>().join(" "),
                });
                rest = &body[n..];
            }
        }
    }
    out
}

/// The sections with every word of `query`, those with one in the heading first.
fn find(sections: &[Section], query: &str) -> Vec<usize> {
    let query = query.to_lowercase();
    let want: Vec<&str> = query.split_whitespace().collect();
    if want.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (i, s) in sections.iter().enumerate() {
        let (head, text) = (s.title.to_lowercase(), s.text.to_lowercase());
        if want.iter().all(|w| head.contains(w) || text.contains(w)) {
            let missing = want.iter().filter(|w| !head.contains(**w)).count();
            out.push((missing, i));
        }
    }
    out.sort();
    out.into_iter().map(|(_, i)| i).collect()
}

/// A piece of `text` round the first word of `query` it has.
fn snippet(text: &str, query: &str) -> String {
    const BEFORE: usize = 40;
    const LONG: usize = 160;
    let chars: Vec<char> = text.chars().collect();
    // (A character each, so that places in it are places in `chars`.)
    let low: Vec<char> = chars
        .iter()
        .map(|c| c.to_lowercase().next().unwrap_or(*c))
        .collect();
    let at = query
        .to_lowercase()
        .split_whitespace()
        .filter_map(|w| {
            let w: Vec<char> = w.chars().collect();
            low.windows(w.len()).position(|x| x == w)
        })
        .min()
        .unwrap_or(0);
    let mut from = at.saturating_sub(BEFORE);
    // From the start of a word.
    while from > 0 && from < at && chars[from - 1] != ' ' {
        from += 1;
    }
    let mut to = (from + LONG).min(chars.len());
    // To the end of one, unless that is far back.
    if to < chars.len()
        && let Some(n) = chars[from..to].iter().rposition(|c| *c == ' ')
        && n > LONG / 2
    {
        to = from + n;
    }
    format!(
        "{}{}{}",
        if from > 0 { "… " } else { "" },
        chars[from..to].iter().collect::<String>(),
        if to < chars.len() { " …" } else { "" }
    )
}

impl Manuals {
    fn blocks(&mut self, p: Page) -> Rc<Vec<Block>> {
        self.pages
            .entry(p)
            .or_insert_with(|| Rc::new(crate::help::parse(text_of(p))))
            .clone()
    }

    fn place(&self) -> Place {
        Place {
            page: self.page,
            offset: self.offset,
        }
    }

    /// Shows page `p` at heading `id`, or at its top; Back leads to where it was.
    fn go(&mut self, p: Page, id: Option<String>) {
        self.back.push(self.place());
        self.forward.clear();
        self.page = p;
        // A page's own heading is its top.
        let top = slug(title(text_of(p)));
        self.goto = id.filter(|i| !i.is_empty() && *i != top);
        self.goto_frames = if self.goto.is_some() { 60 } else { 0 };
        self.set_offset = Some(0.0);
    }

    /// Back, or forward.
    fn step(&mut self, forward: bool) {
        let here = self.place();
        let (from, to) = if forward {
            (&mut self.forward, &mut self.back)
        } else {
            (&mut self.back, &mut self.forward)
        };
        let Some(p) = from.pop() else { return };
        to.push(here);
        self.page = p.page;
        self.set_offset = Some(p.offset);
        self.goto = None;
        self.goto_frames = 0;
    }

    /// The contents: the manual's pages, the sections of the one shown. A click's place.
    fn contents(&mut self, ui: &mut egui::Ui) -> Option<(Page, Option<String>)> {
        let mut to = None;
        let blocks = self.blocks(self.page);
        for (m, manual) in MANUALS.iter().enumerate() {
            if MANUALS.len() > 1 {
                let name = title(text_of((m, 0)));
                if m > 0 {
                    ui.add_space(4.0);
                }
                if bold_label(ui, name).clicked() {
                    to = Some(((m, 0), None));
                }
                // The other manuals' chapters are behind their names.
                if m != self.page.0 {
                    continue;
                }
            }
            for p in 0..manual.1.len() {
                let here = self.page == (m, p);
                indented(ui, CHAPTER, |ui| {
                    if ui.selectable_label(here, page_title((m, p))).clicked() {
                        to = Some(((m, p), None));
                    }
                });
                if !here || p == 0 {
                    continue;
                }
                for b in blocks.iter() {
                    if let Block::Heading { level, id, spans } = b
                        && (2..=3).contains(level)
                    {
                        let by = CHAPTER + f32::from(level - 1) * 12.0;
                        indented(ui, by, |ui| {
                            let text = egui::RichText::new(plain(spans)).weak();
                            if ui.selectable_label(false, text).clicked() {
                                to = Some(((m, p), Some(id.clone())));
                            }
                        });
                    }
                }
            }
        }
        to
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        if MANUALS.is_empty() {
            ui.weak("No manuals in this build.");
            return;
        }
        let wide = ui.available_width() >= NARROW;
        let mut to = None;
        ui.horizontal(|ui| {
            if !wide {
                ui.menu_button("Contents ▼", |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(420.0)
                        .show(ui, |ui| {
                            if let Some(t) = self.contents(ui) {
                                to = Some(t);
                                ui.close();
                            }
                        });
                });
            }
            let button = |ui: &mut egui::Ui, on: bool, name: &str| {
                ui.add_enabled(on, egui::Button::new(name)).clicked()
            };
            if button(ui, !self.back.is_empty(), "Back") {
                self.step(false);
            }
            if button(ui, !self.forward.is_empty(), "Forward") {
                self.step(true);
            }
            let clear = !self.search.is_empty();
            let room = ui.available_width() - if clear { 30.0 } else { 0.0 };
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Search")
                    .desired_width((room - 10.0).clamp(60.0, 320.0)),
            );
            if clear && ui.button("x").on_hover_text("End the search").clicked() {
                self.search.clear();
            }
        });
        ui.separator();
        if self.search != self.searched {
            if self.sections.is_empty() {
                self.sections = sections();
            }
            self.searched = self.search.clone();
            self.found = find(&self.sections, &self.search);
        }
        if wide {
            egui::Panel::left("manuals contents")
                .resizable(true)
                .default_size(210.0)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            if let Some(t) = self.contents(ui) {
                                to = Some(t);
                            }
                        });
                });
        }
        if self.search.trim().is_empty() {
            if let Some(t) = self.page_ui(ui) {
                to = Some(t);
            }
        } else {
            let found = egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(8, 0))
                .show(ui, |ui| self.results(ui));
            to = found.inner.or(to);
        }
        if let Some((p, id)) = to {
            // (The search is over once it has led somewhere.)
            self.search.clear();
            self.go(p, id);
            ui.ctx().request_repaint();
        }
    }

    /// The search's results; the one clicked.
    fn results(&self, ui: &mut egui::Ui) -> Option<(Page, Option<String>)> {
        let mut to = None;
        egui::ScrollArea::vertical()
            .id_salt("manuals found")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.weak(match self.found.len() {
                    0 => "Nothing found.".to_owned(),
                    1 => "1 section".to_owned(),
                    n if n > MOST => format!("{n} sections, the first {MOST}:"),
                    n => format!("{n} sections"),
                });
                for s in self
                    .found
                    .iter()
                    .take(MOST)
                    .filter_map(|i| self.sections.get(*i))
                {
                    ui.add_space(6.0);
                    let page = page_title(s.page);
                    let mut name = if s.title == page || s.title.is_empty() || s.page.1 == 0 {
                        page.to_owned()
                    } else {
                        format!("{page} > {}", s.title)
                    };
                    if MANUALS.len() > 1 {
                        name = format!("{} > {name}", title(text_of((s.page.0, 0))));
                    }
                    let link = ui.visuals().hyperlink_color;
                    if ui.link(egui::RichText::new(name).color(link)).clicked() {
                        to = Some((s.page, Some(s.id.clone())));
                    }
                    ui.label(snippet(&s.text, &self.searched));
                }
            });
        to
    }

    /// The page; where a link clicked leads.
    fn page_ui(&mut self, ui: &mut egui::Ui) -> Option<(Page, Option<String>)> {
        let blocks = self.blocks(self.page);
        let settling = self.goto_frames > 0;
        let at_top = egui::Id::new("help goto at top");
        if settling {
            self.goto_frames -= 1;
            // The heading reached the top last frame: done.
            if ui.ctx().data_mut(|d| d.remove_temp::<bool>(at_top)) == Some(true) {
                self.goto_frames = 0;
            }
            ui.ctx().request_repaint();
        }
        let goto = if self.goto_frames > 0 {
            self.goto.clone()
        } else {
            self.goto = None;
            None
        };
        let mut area = egui::ScrollArea::vertical()
            .id_salt("manuals page")
            .auto_shrink([false, false])
            .animated(false);
        if let Some(y) = self.set_offset.take() {
            area = area.vertical_scroll_offset(y);
        }
        let (mut clicked, mut to) = (None, None);
        let page = self.page;
        let last = MANUALS[page.0].1.len() - 1;
        let out = area.show(ui, |ui| {
            // As the help window: the text takes the column's width.
            let column = ui.available_rect_before_wrap();
            let mut text =
                ui.new_child(egui::UiBuilder::new().max_rect(column.shrink2(egui::vec2(8.0, 0.0))));
            for b in blocks.iter() {
                render(&mut text, b, goto.as_deref(), &mut clicked);
            }
            text.separator();
            text.horizontal_wrapped(|ui| {
                if page.1 > 0 {
                    let p = (page.0, page.1 - 1);
                    if ui.link(format!("Previous: {}", page_title(p))).clicked() {
                        to = Some((p, None));
                    }
                    ui.add_space(24.0);
                }
                if page.1 < last {
                    let p = (page.0, page.1 + 1);
                    if ui.link(format!("Next: {}", page_title(p))).clicked() {
                        to = Some((p, None));
                    }
                }
            });
            text.add_space(12.0);
            ui.advance_cursor_after_rect(egui::Rect::from_min_size(
                column.min,
                egui::vec2(column.width(), text.min_rect().height()),
            ));
        });
        self.offset = out.state.offset.y;
        match clicked {
            Some(Clicked::Anchor(id)) => to = Some((page, Some(id))),
            Some(Clicked::Url(u)) => match follow(page, &u) {
                Some(t) => to = Some(t),
                None => ui.ctx().open_url(egui::OpenUrl::new_tab(u)),
            },
            None => {}
        }
        to
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links(b: &[Block], out: &mut Vec<String>) {
        for b in b {
            let spans: Vec<_> = match b {
                Block::Heading { spans, .. } | Block::Paragraph(spans) => spans.iter().collect(),
                Block::Table { head, rows } => {
                    head.iter().chain(rows.iter().flatten()).flatten().collect()
                }
                Block::List { items, .. } => {
                    items.iter().for_each(|i| links(i, out));
                    Vec::new()
                }
                Block::Quote(i) => {
                    links(i, out);
                    Vec::new()
                }
                _ => Vec::new(),
            };
            out.extend(spans.iter().filter_map(|s| s.link.clone()));
        }
    }

    fn ids(b: &[Block]) -> Vec<&str> {
        b.iter()
            .filter_map(|b| match b {
                Block::Heading { id, .. } => Some(id.as_str()),
                _ => None,
            })
            .collect()
    }

    /// Every page of a manual's folder is linked from its index, starts with its title and
    /// has each heading once; every link leads somewhere.
    #[test]
    fn pages_and_links() {
        assert!(!MANUALS.is_empty());
        let mut wrong = Vec::new();
        for (m, (folder, pages)) in MANUALS.iter().enumerate() {
            let dir = format!("{}/../../manuals/{folder}", env!("CARGO_MANIFEST_DIR"));
            for f in std::fs::read_dir(dir).unwrap() {
                let name = f.unwrap().file_name().to_string_lossy().into_owned();
                if name.ends_with(".md") && !pages.iter().any(|p| p.0 == name) {
                    wrong.push(format!("{folder}: the index has no link to {name}"));
                }
            }
            for (p, (name, md)) in pages.iter().enumerate() {
                let b = crate::help::parse(md);
                if !matches!(&b[0], Block::Heading { level: 1, .. }) {
                    wrong.push(format!("{folder}/{name}: no title"));
                }
                let mut seen = std::collections::HashSet::new();
                for i in ids(&b) {
                    if !seen.insert(i) {
                        wrong.push(format!("{folder}/{name}: two headings are #{i}"));
                    }
                }
                let mut l = Vec::new();
                links(&b, &mut l);
                for l in l.iter().filter(|l| !l.starts_with("https://")) {
                    let ok = follow((m, p), l).is_some_and(|(to, id)| {
                        let there = crate::help::parse(text_of(to));
                        id.is_none_or(|i| ids(&there).contains(&i.as_str()))
                    });
                    if !ok {
                        wrong.push(format!("{folder}/{name}: broken link {l}"));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn searching() {
        let s = sections();
        let first = |q: &str| {
            let f = find(&s, q);
            f.first().map(|i| s[*i].title.clone())
        };
        // A heading's word goes before one in the text, in any case.
        assert_eq!(first("CLOSURES").as_deref(), Some("Closures"));
        assert_eq!(first("static members").as_deref(), Some("Static members"));
        assert_eq!(first("no such words here zzz"), None);
        assert!(find(&s, "  ").is_empty());
        // Inside examples and tables too.
        assert!(!find(&s, "releaseOutside").is_empty());
        assert_eq!(snippet("one two three", "TWO"), "one two three");
        let long = "word ".repeat(60) + "needle " + &"tail ".repeat(60);
        let t = snippet(&long, "needle");
        assert!(
            t.starts_with("… word") && t.contains("needle") && t.ends_with(" …"),
            "{t}"
        );
        assert_eq!(snippet("İstanbul is été", "ÉTÉ"), "İstanbul is été");
    }

    #[test]
    fn back_and_forward() {
        let mut m = Manuals::default();
        m.go((0, 3), None);
        m.offset = 120.0;
        m.go((0, 5), Some("logic".into()));
        assert_eq!((m.page, m.goto.as_deref()), ((0, 5), Some("logic")));
        m.step(false);
        assert_eq!((m.page, m.set_offset), ((0, 3), Some(120.0)));
        m.step(false);
        assert_eq!(m.page, (0, 0));
        m.step(false);
        assert_eq!(m.page, (0, 0));
        m.step(true);
        m.step(true);
        assert_eq!(m.page, (0, 5));
        // Going somewhere else ends Forward.
        m.step(false);
        m.go((0, 1), None);
        assert!(m.forward.is_empty());
    }

    /// Every page draws, narrow and wide, no wider than the panel.
    #[test]
    fn pages_draw() {
        for width in [320.0, 900.0] {
            let ctx = egui::Context::default();
            crate::theme::apply(&ctx);
            let mut m = Manuals::default();
            for p in 0..MANUALS[0].1.len() {
                m.go((0, p), None);
                for _ in 0..3 {
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 600.0),
                        )),
                        ..Default::default()
                    };
                    let mut used = 0.0;
                    let mut o = ctx.run_ui(input, |ui| {
                        m.show(ui);
                        used = ui.min_rect().width();
                    });
                    o.textures_delta.clear();
                    assert!(used <= width + 0.5, "page {p}: {used} of {width}");
                }
            }
        }
    }
}
