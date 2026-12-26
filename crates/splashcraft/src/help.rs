//! Help ▸ SplashCraft Help: a window showing the user guide (`help/splashcraft-help.md`,
//! compiled in), rendered from Markdown with a Sections popup to jump to a heading. Links to
//! `#section-id` scroll there; other links open in the browser.
//!
//! The renderer covers what the guide uses: headings, paragraphs, emphasis, inline code, code
//! blocks, lists (nested), block quotes, tables, rules and links. The Manuals panel
//! ([`crate::manuals`]) draws its pages with it too.

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

/// The guide's text.
const GUIDE: &str = include_str!("../help/splashcraft-help.md");

/// A run of inline text.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Span {
    pub(crate) text: String,
    bold: bool,
    italic: bool,
    code: bool,
    pub(crate) link: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Block {
    Heading {
        level: u8,
        id: String,
        spans: Vec<Span>,
    },
    Paragraph(Vec<Span>),
    Code {
        /// The word after the fence, without the marks after its `?`.
        lang: String,
        text: String,
    },
    List {
        start: Option<u64>,
        items: Vec<Vec<Block>>,
    },
    Quote(Vec<Block>),
    Table {
        head: Vec<Vec<Span>>,
        rows: Vec<Vec<Vec<Span>>>,
    },
    Rule,
}

pub(crate) use manuals::slug;

pub(crate) fn plain(spans: &[Span]) -> String {
    spans.iter().map(|s| s.text.as_str()).collect()
}

/// Parses Markdown into blocks.
pub(crate) fn parse(md: &str) -> Vec<Block> {
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    let events: Vec<Event> = Parser::new_ext(md, opts).collect();
    let mut i = 0;
    blocks(&events, &mut i, None)
}

/// Blocks until the end tag `until` (or the end).
fn blocks(ev: &[Event], i: &mut usize, until: Option<TagEnd>) -> Vec<Block> {
    let mut out = Vec::new();
    // Loose text in a tight list item becomes a paragraph.
    let mut loose: Vec<Span> = Vec::new();
    let flush = |loose: &mut Vec<Span>, out: &mut Vec<Block>| {
        if !loose.is_empty() {
            out.push(Block::Paragraph(std::mem::take(loose)));
        }
    };
    while *i < ev.len() {
        let e = ev[*i].clone();
        *i += 1;
        match e {
            Event::End(t) if Some(t) == until => break,
            Event::Start(Tag::Heading { level, .. }) => {
                flush(&mut loose, &mut out);
                let spans = inline(ev, i, TagEnd::Heading(level));
                let level = match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    HeadingLevel::H3 => 3,
                    _ => 4,
                };
                out.push(Block::Heading {
                    level,
                    id: slug(&plain(&spans)),
                    spans,
                });
            }
            Event::Start(Tag::Paragraph) => {
                flush(&mut loose, &mut out);
                out.push(Block::Paragraph(inline(ev, i, TagEnd::Paragraph)));
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                flush(&mut loose, &mut out);
                let lang = match &kind {
                    CodeBlockKind::Fenced(i) => i.split(['?', ' ']).next().unwrap_or("").to_owned(),
                    CodeBlockKind::Indented => String::new(),
                };
                let mut s = String::new();
                while *i < ev.len() {
                    let e = &ev[*i];
                    *i += 1;
                    match e {
                        Event::Text(t) => s.push_str(t),
                        Event::End(TagEnd::CodeBlock) => break,
                        _ => {}
                    }
                }
                out.push(Block::Code {
                    lang,
                    text: s.trim_end().to_owned(),
                });
            }
            Event::Start(Tag::List(start)) => {
                flush(&mut loose, &mut out);
                let mut items = Vec::new();
                while *i < ev.len() {
                    match &ev[*i] {
                        Event::Start(Tag::Item) => {
                            *i += 1;
                            items.push(blocks(ev, i, Some(TagEnd::Item)));
                        }
                        Event::End(TagEnd::List(_)) => {
                            *i += 1;
                            break;
                        }
                        _ => *i += 1,
                    }
                }
                out.push(Block::List { start, items });
            }
            Event::Start(Tag::BlockQuote(_)) => {
                flush(&mut loose, &mut out);
                out.push(Block::Quote(blocks(ev, i, Some(TagEnd::BlockQuote(None)))));
            }
            Event::Start(Tag::Table(_)) => {
                flush(&mut loose, &mut out);
                let mut head = Vec::new();
                let mut rows: Vec<Vec<Vec<Span>>> = Vec::new();
                let mut in_head = false;
                while *i < ev.len() {
                    let e = ev[*i].clone();
                    *i += 1;
                    match e {
                        Event::Start(Tag::TableHead) => in_head = true,
                        Event::End(TagEnd::TableHead) => in_head = false,
                        Event::Start(Tag::TableRow) => rows.push(Vec::new()),
                        Event::Start(Tag::TableCell) => {
                            let cell = inline(ev, i, TagEnd::TableCell);
                            if in_head {
                                head.push(cell);
                            } else if let Some(r) = rows.last_mut() {
                                r.push(cell);
                            }
                        }
                        Event::End(TagEnd::Table) => break,
                        _ => {}
                    }
                }
                out.push(Block::Table { head, rows });
            }
            Event::Rule => {
                flush(&mut loose, &mut out);
                out.push(Block::Rule);
            }
            // Tight list items hold their text directly.
            Event::Text(_)
            | Event::Code(_)
            | Event::Start(Tag::Strong | Tag::Emphasis | Tag::Link { .. }) => {
                *i -= 1;
                loose.extend(inline_until_block(ev, i));
            }
            _ => {}
        }
    }
    flush(&mut loose, &mut out);
    out
}

/// Inline spans up to the next block-level event (for tight list items).
fn inline_until_block(ev: &[Event], i: &mut usize) -> Vec<Span> {
    let mut st = InlineState::default();
    while *i < ev.len() {
        match &ev[*i] {
            Event::Start(
                Tag::List(_)
                | Tag::Paragraph
                | Tag::CodeBlock(_)
                | Tag::BlockQuote(_)
                | Tag::Heading { .. }
                | Tag::Table(_),
            )
            | Event::End(TagEnd::Item) => break,
            e => {
                st.event(e);
                *i += 1;
            }
        }
    }
    st.out
}

#[derive(Default)]
struct InlineState {
    out: Vec<Span>,
    bold: u32,
    italic: u32,
    link: Option<String>,
}

impl InlineState {
    fn push(&mut self, text: &str, code: bool) {
        self.out.push(Span {
            text: text.to_owned(),
            bold: self.bold > 0,
            italic: self.italic > 0,
            code,
            link: self.link.clone(),
        });
    }

    fn event(&mut self, e: &Event) {
        match e {
            Event::Text(t) => self.push(t, false),
            Event::Code(t) => self.push(t, true),
            Event::SoftBreak => self.push(" ", false),
            Event::HardBreak => self.push("\n", false),
            Event::Start(Tag::Strong) => self.bold += 1,
            Event::End(TagEnd::Strong) => self.bold = self.bold.saturating_sub(1),
            Event::Start(Tag::Emphasis) => self.italic += 1,
            Event::End(TagEnd::Emphasis) => self.italic = self.italic.saturating_sub(1),
            Event::Start(Tag::Link { dest_url, .. }) => self.link = Some(dest_url.to_string()),
            Event::End(TagEnd::Link) => self.link = None,
            _ => {}
        }
    }
}

/// Inline spans up to end tag `end`.
fn inline(ev: &[Event], i: &mut usize, end: TagEnd) -> Vec<Span> {
    let mut st = InlineState::default();
    while *i < ev.len() {
        let e = &ev[*i];
        *i += 1;
        if *e == Event::End(end) {
            break;
        }
        st.event(e);
    }
    st.out
}

/// The window's state.
#[derive(Default)]
pub struct Help {
    pub open: bool,
    blocks: Vec<Block>,
    /// A heading to scroll to on the next frame.
    goto: Option<String>,
    /// More frames to scroll to `goto` on, without animation, after Help opens at it: while
    /// the new window settles one scroll lands elsewhere, so it goes on until the heading is
    /// at the top (at most this many frames).
    goto_frames: u8,
}

/// What a click in the text asked for.
pub(crate) enum Clicked {
    Anchor(String),
    Url(String),
}

/// The guide's section about panel `name` (a tab's title, e.g. "COLOR"): the first heading
/// that starts with the name, else one naming "<name> panel", else one naming it at all.
pub fn panel_section(name: &str) -> Option<String> {
    let name = name.trim().to_lowercase();
    if name.is_empty() {
        return None;
    }
    let heads: Vec<String> = GUIDE
        .lines()
        .filter_map(|l| l.strip_prefix("## "))
        .map(str::to_owned)
        .collect();
    let low = |h: &String| h.to_lowercase();
    let word = |h: &str| {
        h.split(|c: char| !c.is_alphanumeric())
            .collect::<Vec<_>>()
            .windows(name.split(' ').count())
            .any(|w| w.join(" ") == name)
    };
    heads
        .iter()
        .find(|h| low(h).starts_with(&name))
        .or_else(|| {
            heads
                .iter()
                .find(|h| low(h).contains(&format!("{name} panel")))
        })
        .or_else(|| heads.iter().find(|h| word(&low(h))))
        .map(|h| slug(h))
}

impl Help {
    /// Opens the guide (at section `id`, when given).
    pub fn open_at(&mut self, id: Option<&str>) {
        self.open = true;
        self.goto = id.map(str::to_owned);
        self.goto_frames = if id.is_some() { 60 } else { 0 };
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        if self.blocks.is_empty() {
            self.blocks = parse(GUIDE);
        }
        let mut open = true;
        let mut clicked = None;
        egui::Window::new("SplashCraft Help")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size(egui::vec2(720.0, 620.0))
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.menu_button("Sections ▼", |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(420.0)
                            .show(ui, |ui| {
                                for b in &self.blocks {
                                    if let Block::Heading { level, id, spans } = b
                                        && *level <= 3
                                    {
                                        ui.horizontal(|ui| {
                                            ui.add_space(f32::from(level.saturating_sub(1)) * 14.0);
                                            let text = egui::RichText::new(plain(spans));
                                            let text =
                                                if *level == 1 { text.strong() } else { text };
                                            if ui.button(text).clicked() {
                                                self.goto = Some(id.clone());
                                                ui.close();
                                            }
                                        });
                                    }
                                }
                            });
                    });
                    if ui.button("Top").clicked() {
                        self.goto = self.blocks.iter().find_map(|b| match b {
                            Block::Heading { id, .. } => Some(id.clone()),
                            _ => None,
                        });
                    }
                    if let Some(dir) = crate::spelling::config_dir() {
                        ui.separator();
                        ui.label(egui::RichText::new("Settings folder:").weak());
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(dir.to_string_lossy()).monospace(),
                            )
                            .truncate(),
                        );
                    }
                });
                ui.separator();
                let goto = self.goto.clone();
                let settling = self.goto_frames > 0;
                let at_top = egui::Id::new("help goto at top");
                if settling {
                    self.goto_frames -= 1;
                    // The heading reached the top last frame: done.
                    if ui.ctx().data_mut(|d| d.remove_temp::<bool>(at_top)) == Some(true) {
                        self.goto_frames = 0;
                    }
                    ui.ctx().request_repaint();
                } else {
                    self.goto = None;
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .animated(!settling)
                    .show(ui, |ui| {
                        // The text takes the column's width, whatever its own: a line can come
                        // out a fraction of a point wider, and a window that grew by that
                        // wrapped its text anew and grew again, frame after frame.
                        let column = ui.available_rect_before_wrap();
                        let mut text = ui.new_child(egui::UiBuilder::new().max_rect(column));
                        for b in &self.blocks {
                            render(&mut text, b, goto.as_deref(), &mut clicked);
                        }
                        ui.advance_cursor_after_rect(egui::Rect::from_min_size(
                            column.min,
                            egui::vec2(column.width(), text.min_rect().height()),
                        ));
                    });
            });
        match clicked {
            Some(Clicked::Anchor(id)) => self.goto = Some(id),
            Some(Clicked::Url(u)) => ctx.open_url(egui::OpenUrl::new_tab(u)),
            None => {}
        }
        if !open {
            self.open = false;
        }
    }
}

/// Draws spans as wrapped text; links are clickable.
fn spans_ui(
    ui: &mut egui::Ui,
    spans: &[Span],
    size: f32,
    strong: bool,
    clicked: &mut Option<Clicked>,
) {
    let visuals = ui.visuals().clone();
    let body = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for s in spans {
            let mut t = egui::RichText::new(&s.text).size(size);
            if s.code {
                t = t.monospace().background_color(visuals.extreme_bg_color);
            }
            if s.bold || strong {
                t = t.strong();
            }
            if s.italic {
                t = t.italics();
            }
            match &s.link {
                Some(url) => {
                    let r = ui.add(
                        egui::Label::new(t.color(visuals.hyperlink_color).underline())
                            .sense(egui::Sense::click()),
                    );
                    let r = r
                        .on_hover_text(url)
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if r.clicked() {
                        *clicked = Some(match url.strip_prefix('#') {
                            Some(id) => Clicked::Anchor(id.to_owned()),
                            None => Clicked::Url(url.clone()),
                        });
                    }
                }
                None => {
                    ui.add(egui::Label::new(t).wrap_mode(egui::TextWrapMode::Wrap));
                }
            }
        }
    };
    ui.horizontal_wrapped(body);
}

/// The widths of a table's columns within `room`: as wide as their text if that fits, else each at
/// least its longest word, and the rest shared by how much more each would take.
fn column_widths(natural: &[f32], least: &[f32], room: f32) -> Vec<f32> {
    let (all, min) = (natural.iter().sum::<f32>(), least.iter().sum::<f32>());
    if all <= room {
        return natural.to_vec();
    }
    if min >= room {
        return least.to_vec();
    }
    let part = (room - min) / (all - min);
    natural
        .iter()
        .zip(least)
        .map(|(n, l)| l + (n - l) * part)
        .collect()
}

/// A table with its text wrapped to the width there is; one whose words alone are wider scrolls
/// (it doesn't widen the window).
fn table(
    ui: &mut egui::Ui,
    head: &[Vec<Span>],
    rows: &[Vec<Vec<Span>>],
    size: f32,
    clicked: &mut Option<Clicked>,
) {
    const GAP: f32 = 16.0;
    let cols = head.len();
    let (mut natural, mut least) = (vec![0.0f32; cols], vec![0.0f32; cols]);
    let mut measure = |cell: &[Span], col: usize, strong: bool| {
        let mut width = 0.0;
        for s in cell {
            let style = if s.code {
                egui::FontFamily::Monospace
            } else {
                egui::FontFamily::Proportional
            };
            let font = egui::FontId::new(size, style);
            let wide = |t: &str| {
                let g =
                    ui.painter()
                        .layout_no_wrap(t.to_owned(), font.clone(), egui::Color32::WHITE);
                g.size().x * if s.bold || strong { 1.05 } else { 1.0 }
            };
            width += wide(&s.text);
            for w in s.text.split_whitespace() {
                least[col] = least[col].max(wide(w).min(220.0) + 2.0);
            }
        }
        natural[col] = natural[col].max(width + 2.0);
    };
    for (i, c) in head.iter().enumerate() {
        measure(c, i, true);
    }
    for r in rows {
        for (i, c) in r.iter().enumerate().take(cols) {
            measure(c, i, false);
        }
    }
    let room = ui.available_width() - GAP * cols as f32;
    let widths = column_widths(&natural, &least, room);
    let id = ui.next_auto_id();
    let stripe = ui.visuals().faint_bg_color;
    egui::ScrollArea::horizontal().id_salt(id).show(ui, |ui| {
        let lines = std::iter::once((head, true)).chain(rows.iter().map(|r| (r.as_slice(), false)));
        for (n, (cells, strong)) in lines.enumerate() {
            let back = ui.painter().add(egui::Shape::Noop);
            let r = ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for (c, w) in cells.iter().zip(&widths) {
                    ui.vertical(|ui| {
                        ui.set_width(*w);
                        spans_ui(ui, c, size, strong, clicked);
                    });
                }
            });
            if n % 2 == 1 {
                let r = r.response.rect.expand2(egui::vec2(0.0, 2.0));
                ui.painter()
                    .set(back, egui::Shape::rect_filled(r, 0.0, stripe));
            }
        }
    });
}

pub(crate) fn render(
    ui: &mut egui::Ui,
    b: &Block,
    goto: Option<&str>,
    clicked: &mut Option<Clicked>,
) {
    let body = egui::TextStyle::Body.resolve(ui.style()).size;
    match b {
        Block::Heading { level, id, spans } => {
            ui.add_space(if *level <= 2 { 12.0 } else { 6.0 });
            let size = match level {
                1 => body * 1.7,
                2 => body * 1.35,
                3 => body * 1.15,
                _ => body,
            };
            let r = ui
                .scope(|ui| spans_ui(ui, spans, size, true, clicked))
                .response;
            if goto == Some(id.as_str()) {
                let top = (r.rect.top() - ui.clip_rect().top()).abs() < 1.0;
                ui.ctx()
                    .data_mut(|d| d.insert_temp(egui::Id::new("help goto at top"), top));
                ui.scroll_to_rect(r.rect, Some(egui::Align::TOP));
            }
            if *level <= 2 {
                ui.separator();
            }
        }
        Block::Paragraph(spans) => {
            spans_ui(ui, spans, body, false, clicked);
            ui.add_space(6.0);
        }
        Block::Code { lang, text } => {
            // Scripts in the script editors' colours, on their ground.
            let script =
                lang == "as" || lang == "as3" || lang == "jsfl" || lang == "avm1" || lang == "avm2";
            let fill = if script {
                ui.visuals().extreme_bg_color
            } else {
                ui.visuals().faint_bg_color
            };
            egui::Frame::new()
                .fill(fill)
                .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                .inner_margin(egui::Margin::same(8))
                .corner_radius(4.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if script {
                        let font = egui::TextStyle::Monospace.resolve(ui.style());
                        let words = crate::code_color::words(lang == "as3");
                        ui.label(crate::code_color::job(text, words, font));
                    } else {
                        ui.label(egui::RichText::new(text).monospace());
                    }
                });
            ui.add_space(6.0);
        }
        Block::List { start, items } => {
            for (n, item) in items.iter().enumerate() {
                let marker = match start {
                    Some(s) => format!("{}.", s + n as u64),
                    None => "•".to_owned(),
                };
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(18.0, body),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.label(marker);
                        },
                    );
                    ui.vertical(|ui| {
                        for b in item {
                            render(ui, b, goto, clicked);
                        }
                    });
                });
            }
            ui.add_space(4.0);
        }
        Block::Quote(inner) => {
            egui::Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .inner_margin(egui::Margin::symmetric(10, 6))
                .stroke(egui::Stroke::new(
                    1.0,
                    ui.visuals().widgets.noninteractive.bg_stroke.color,
                ))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for b in inner {
                        render(ui, b, goto, clicked);
                    }
                });
            ui.add_space(6.0);
        }
        Block::Table { head, rows } => {
            table(ui, head, rows, body, clicked);
            ui.add_space(6.0);
        }
        Block::Rule => {
            ui.separator();
        }
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn tables_fit_their_room() {
        assert_eq!(
            column_widths(&[50.0, 60.0], &[10.0, 20.0], 200.0),
            [50.0, 60.0]
        );
        assert_eq!(
            column_widths(&[100.0, 300.0], &[50.0, 50.0], 200.0),
            [66.66667, 133.33334]
        );
        assert_eq!(
            column_widths(&[100.0, 300.0], &[50.0, 80.0], 90.0),
            [50.0, 80.0]
        );
    }

    /// The tab menu's Help finds the panel's section.
    /// The sections the app opens Help at by name (Help on Component, Font Embedding's Help,
    /// the Project panel's) are headings of the guide.
    #[test]
    fn named_sections_exist() {
        for id in [
            "components-and-common-libraries",
            "font-embedding",
            "project-panel",
            "actions-panel-and-code-snippets",
            "scripts-panel",
        ] {
            assert!(
                GUIDE
                    .lines()
                    .filter_map(|l| l.trim_start_matches('#').strip_prefix(' '))
                    .any(|h| slug(h) == id),
                "{id}"
            );
        }
    }

    #[test]
    fn panel_sections() {
        assert_eq!(panel_section("COLOR").as_deref(), Some("color-panel"));
        assert_eq!(
            panel_section("COMPILER ERRORS").as_deref(),
            Some("compiler-errors")
        );
        assert_eq!(
            panel_section("PROPERTIES").as_deref(),
            Some("more-in-the-properties-panel")
        );
        assert_eq!(panel_section("ACTIONS - FRAME").as_deref(), None);
        assert_eq!(panel_section("").as_deref(), None);
    }

    use super::*;

    /// The window's width over `frames` frames at scale `ppp` on a `screen`, after its corner
    /// was dragged by `drag` when given; scrolled through from frame 100 on with `scroll`.
    fn widths(
        ppp: f32,
        screen: egui::Vec2,
        drag: Option<egui::Vec2>,
        scroll: bool,
        goto: Option<&str>,
        frames: u32,
    ) -> Vec<f32> {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        ctx.set_pixels_per_point(ppp);
        let mut h = Help::default();
        h.open_at(goto);
        let mut out: Vec<f32> = Vec::new();
        let mut corner = egui::Pos2::ZERO;
        let id = egui::Id::new(Some(std::borrow::Cow::Borrowed("SplashCraft Help")));
        for n in 0..frames {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen)),
                time: Some(f64::from(n) / 60.0),
                ..Default::default()
            };
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let e = &mut input.events;
            match (n, drag) {
                (70, Some(_)) => e.push(egui::Event::PointerMoved(corner)),
                (72, Some(_)) => e.push(button(corner, true)),
                (73..=80, Some(d)) => e.push(egui::Event::PointerMoved(
                    corner + d * ((n - 72) as f32 / 8.0),
                )),
                (82, Some(d)) => e.push(button(corner + d, false)),
                (90, _) => e.push(egui::Event::PointerMoved((screen * 0.5).to_pos2())),
                (100.., _) if scroll => e.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -300.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                }),
                _ => {}
            }
            let mut o = ctx.run_ui(input, |ui| h.show(ui.ctx()));
            o.textures_delta.clear();
            if let Some(r) = ctx.memory(|m| m.area_rect(id)) {
                out.push(r.width());
                if n < 70 {
                    corner = r.max - egui::vec2(3.0, 3.0);
                }
            }
        }
        out
    }

    /// The window keeps the width it opens with or is dragged to, at any scale: a line a
    /// fraction of a point too wide doesn't widen it.
    #[test]
    fn the_window_keeps_its_width() {
        let drags = [
            None,
            Some(egui::vec2(-203.3, -100.0)),
            Some(egui::vec2(40.7, 10.0)),
        ];
        std::thread::scope(|sc| {
            for ppp in [1.0f32, 1.1, 1.25, 1.3333, 1.5, 1.75, 2.0] {
                sc.spawn(move || {
                    for drag in drags {
                        let w = widths(ppp, egui::vec2(1500.0, 900.0), drag, true, None, 140);
                        let from = if drag.is_some() { 95 } else { 5 };
                        let (first, last) = (w[from], w[w.len() - 1]);
                        assert!(
                            (last - first).abs() < 0.5,
                            "{ppp} {drag:?}: {first} to {last}"
                        );
                        if let Some(d) = drag {
                            let moved = last - w[60];
                            assert!(moved * d.x > 0.0, "{ppp} {drag:?}: {moved}");
                        }
                    }
                });
            }
        });
    }

    #[test]
    fn parses_the_guide() {
        let b = parse(GUIDE);
        let headings: Vec<&str> = b
            .iter()
            .filter_map(|b| match b {
                Block::Heading { id, .. } => Some(id.as_str()),
                _ => None,
            })
            .collect();
        assert!(headings.len() > 5, "{headings:?}");
        // Every #anchor link names a heading.
        fn links(b: &[Block], out: &mut Vec<String>) {
            for b in b {
                let spans: Vec<&Span> = match b {
                    Block::Heading { spans, .. } | Block::Paragraph(spans) => {
                        spans.iter().collect()
                    }
                    Block::Table { head, rows } => {
                        head.iter().chain(rows.iter().flatten()).flatten().collect()
                    }
                    Block::List { items, .. } => {
                        for i in items {
                            links(i, out);
                        }
                        Vec::new()
                    }
                    Block::Quote(i) => {
                        links(i, out);
                        Vec::new()
                    }
                    _ => Vec::new(),
                };
                out.extend(
                    spans
                        .iter()
                        .filter_map(|s| s.link.as_deref()?.strip_prefix('#').map(str::to_owned)),
                );
            }
        }
        let mut l = Vec::new();
        links(&b, &mut l);
        for id in l {
            assert!(headings.contains(&id.as_str()), "broken link #{id}");
        }
    }

    #[test]
    fn markdown_blocks() {
        let b = parse(
            "# Hi there!\n\nSome **bold** and `code`, a [link](#hi-there).\n\n- one\n- two\n  - nested\n\n```\nx = 1\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n",
        );
        assert!(matches!(&b[0], Block::Heading { level: 1, id, .. } if id == "hi-there"));
        let Block::Paragraph(p) = &b[1] else {
            panic!("{:?}", b[1])
        };
        assert!(p.iter().any(|s| s.bold && s.text == "bold"));
        assert!(p.iter().any(|s| s.code && s.text == "code"));
        assert!(p.iter().any(|s| s.link.as_deref() == Some("#hi-there")));
        let Block::List { items, .. } = &b[2] else {
            panic!("{:?}", b[2])
        };
        assert_eq!(items.len(), 2);
        assert!(matches!(items[1].last(), Some(Block::List { .. })));
        let code = |lang: &str, text: &str| Block::Code {
            lang: lang.into(),
            text: text.into(),
        };
        assert_eq!(b[3], code("", "x = 1"));
        assert_eq!(parse("```as?v=6\nx\n```\n"), [code("as", "x")]);
        assert!(matches!(&b[4], Block::Table { head, rows } if head.len() == 2 && rows.len() == 1));
    }
}
