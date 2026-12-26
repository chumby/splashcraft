//! The manuals as a static web site: a page for each page, with the manual's contents beside it,
//! and a search over all of them that runs in the browser. Every link in it is relative, so it
//! also works from a folder.

use crate::{Manual, code, slug, title};
use pulldown_cmark::{CodeBlockKind, CowStr, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::fmt::Write as _;

const STYLE: &str = include_str!("../web/style.css");
const SCRIPT: &str = include_str!("../web/search.js");
const ICON: &[u8] = include_bytes!("../../splashcraft/assets/icon.png");

/// A heading and the words under it.
#[derive(Debug, Default)]
struct Section {
    level: u8,
    /// Its anchor (empty for what is before the first heading) and its text.
    id: String,
    title: String,
    text: String,
    /// The names it explains: those that begin a table's row or a paragraph.
    names: Vec<String>,
}

#[derive(Debug)]
struct Made {
    html: String,
    sections: Vec<Section>,
    /// The first paragraph as plain text.
    lead: String,
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    code::escape(text, &mut out);
    out
}

/// `types.md#numbers` as `types.html#numbers`; other addresses as they are.
fn link(to: &str) -> String {
    let (file, id) = to.split_once('#').map_or((to, ""), |(f, i)| (f, i));
    match file.strip_suffix(".md").filter(|_| !to.contains("://")) {
        Some(f) if id.is_empty() => format!("{f}.html"),
        Some(f) => format!("{f}.html#{id}"),
        None => to.to_owned(),
    }
}

fn level(l: HeadingLevel) -> u8 {
    match l {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        _ => 4,
    }
}

/// A page's Markdown as HTML.
fn page(md: &str) -> Made {
    let mut events = Parser::new_ext(md, Options::ENABLE_TABLES);
    let mut m = Made {
        html: String::with_capacity(md.len() * 2),
        sections: vec![Section::default()],
        lead: String::new(),
    };
    // The heading being read: where its HTML begins, and its plain text.
    let mut heading: Option<(usize, String)> = None;
    let mut paragraph: Option<String> = None;
    let mut in_head = false;
    // Whether a name here is one that is being explained: a paragraph's first word, or in a
    // row's first cell (in the second after a code such as `0x1B`).
    let mut names = false;
    let mut cell = 0;
    // The last block was an example, whose output may follow; it doesn't compile.
    let (mut example, mut fails) = (false, false);
    let h = |m: &mut Made, s: &str| m.html.push_str(s);
    while let Some(e) = events.next() {
        if let Event::Start(Tag::CodeBlock(kind)) = &e {
            let fence = match kind {
                CodeBlockKind::Fenced(f) => f.clone(),
                CodeBlockKind::Indented => CowStr::Borrowed(""),
            };
            let (lang, marks) = fence.split_once('?').unwrap_or((&fence, ""));
            let mut text = String::new();
            for e in events.by_ref() {
                match e {
                    Event::Text(t) => text.push_str(&t),
                    Event::End(TagEnd::CodeBlock) => break,
                    _ => {}
                }
            }
            let text = text.trim_end();
            let output = marks == "output" && example;
            let label = match (output, fails) {
                (true, true) => "Message",
                (true, false) => "Output",
                _ => "",
            };
            let file = marks.split('&').find_map(|k| k.strip_prefix("file="));
            if output {
                let _ = write!(m.html, "<div class=\"output\"><p>{label}</p>");
            } else if let Some(f) = file {
                let _ = write!(m.html, "<div class=\"file\"><p>{}</p>", escape(f));
            }
            let _ = write!(
                m.html,
                "<pre tabindex=\"0\"><code>{}</code></pre>",
                code::html(lang, text)
            );
            if output || file.is_some() {
                h(&mut m, "</div>");
            }
            h(&mut m, "\n");
            example = !lang.is_empty() && lang != "text";
            fails = marks.split('&').any(|k| k == "error" || k == "warning");
            if let Some(s) = m.sections.last_mut() {
                s.text.push_str(text);
                s.text.push(' ');
            }
            continue;
        }
        if matches!(e, Event::Start(_)) {
            example = false;
        }
        match e {
            Event::Start(Tag::Heading { .. }) => heading = Some((m.html.len(), String::new())),
            Event::End(TagEnd::Heading(l)) => {
                let Some((at, text)) = heading.take() else {
                    continue;
                };
                let (n, id) = (level(l), slug(&text));
                let inner = m.html.split_off(at);
                let mark = if n == 1 {
                    String::new()
                } else {
                    let name = escape(&text);
                    format!("<a class=\"mark\" href=\"#{id}\" aria-label=\"Link to {name}\">#</a>")
                };
                let _ = writeln!(m.html, "<h{n} id=\"{id}\">{inner}{mark}</h{n}>");
                m.sections.push(Section {
                    level: n,
                    id,
                    title: text,
                    ..Section::default()
                });
            }
            Event::Text(t) => {
                if paragraph.is_some() {
                    names = false;
                } else if cell == 1 && t.starts_with("0x") {
                    cell = 0;
                } else if cell == 1
                    && t.bytes().all(|b| b.is_ascii_digit())
                    && let Some(s) = m.sections.last_mut()
                {
                    // The number of a message.
                    s.names.push(t.to_string());
                }
                add(&mut m, &mut heading, &mut paragraph, &t, &escape(&t));
            }
            Event::Code(t) => {
                if (names || cell == 1)
                    && heading.is_none()
                    && let Some(s) = m.sections.last_mut()
                {
                    let end = t.find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '$')));
                    let name = &t[..end.unwrap_or(t.len())];
                    if name.len() > 1 {
                        s.names.push(name.to_lowercase());
                    }
                }
                let html = format!("<code>{}</code>", escape(&t));
                add(&mut m, &mut heading, &mut paragraph, &t, &html);
            }
            Event::SoftBreak => add(&mut m, &mut heading, &mut paragraph, " ", "\n"),
            Event::HardBreak => add(&mut m, &mut heading, &mut paragraph, " ", "<br>"),
            Event::Rule => h(&mut m, "<hr>\n"),
            Event::Start(Tag::Paragraph) => {
                paragraph = Some(String::new());
                names = true;
                h(&mut m, "<p>");
            }
            Event::End(TagEnd::Paragraph) => {
                h(&mut m, "</p>\n");
                names = false;
                if let Some(t) = paragraph.take().filter(|_| m.lead.is_empty()) {
                    m.lead = t;
                }
                space(&mut m);
            }
            Event::Start(Tag::Strong) => h(&mut m, "<strong>"),
            Event::End(TagEnd::Strong) => h(&mut m, "</strong>"),
            Event::Start(Tag::Emphasis) => h(&mut m, "<em>"),
            Event::End(TagEnd::Emphasis) => h(&mut m, "</em>"),
            Event::Start(Tag::Link { dest_url, .. }) => {
                let _ = write!(m.html, "<a href=\"{}\">", escape(&link(&dest_url)));
            }
            Event::End(TagEnd::Link) => h(&mut m, "</a>"),
            Event::Start(Tag::List(None)) => h(&mut m, "<ul>\n"),
            Event::Start(Tag::List(Some(1))) => h(&mut m, "<ol>\n"),
            Event::Start(Tag::List(Some(n))) => {
                let _ = writeln!(m.html, "<ol start=\"{n}\">");
            }
            Event::End(TagEnd::List(ordered)) => {
                h(&mut m, if ordered { "</ol>\n" } else { "</ul>\n" });
            }
            Event::Start(Tag::Item) => h(&mut m, "<li>"),
            Event::End(TagEnd::Item) => {
                h(&mut m, "</li>\n");
                space(&mut m);
            }
            Event::Start(Tag::BlockQuote(_)) => h(&mut m, "<blockquote>\n"),
            Event::End(TagEnd::BlockQuote(_)) => h(&mut m, "</blockquote>\n"),
            Event::Start(Tag::Table(_)) => {
                h(&mut m, "<div class=\"table\" tabindex=\"0\"><table>\n");
            }
            Event::End(TagEnd::Table) => {
                cell = 0;
                h(&mut m, "</tbody></table></div>\n");
            }
            Event::Start(Tag::TableHead) => {
                in_head = true;
                h(&mut m, "<thead><tr>");
            }
            Event::End(TagEnd::TableHead) => {
                in_head = false;
                h(&mut m, "</tr></thead>\n<tbody>\n");
            }
            Event::Start(Tag::TableRow) => {
                cell = 0;
                h(&mut m, "<tr>");
            }
            Event::End(TagEnd::TableRow) => h(&mut m, "</tr>\n"),
            Event::Start(Tag::TableCell) => {
                cell += usize::from(!in_head);
                h(
                    &mut m,
                    if in_head {
                        "<th scope=\"col\">"
                    } else {
                        "<td>"
                    },
                );
            }
            Event::End(TagEnd::TableCell) => {
                h(&mut m, if in_head { "</th>" } else { "</td>" });
                space(&mut m);
            }
            _ => {}
        }
    }
    m
}

/// Inline text, plain and as HTML, for the page and for what is being read.
fn add(
    m: &mut Made,
    heading: &mut Option<(usize, String)>,
    paragraph: &mut Option<String>,
    plain: &str,
    html: &str,
) {
    m.html.push_str(html);
    if let Some((_, t)) = heading {
        t.push_str(plain);
        return;
    }
    if let Some(t) = paragraph {
        t.push_str(plain);
    }
    if let Some(s) = m.sections.last_mut() {
        s.text.push_str(plain);
    }
}

fn space(m: &mut Made) {
    if let Some(s) = m.sections.last_mut() {
        s.text.push(' ');
    }
}

/// At most about `most` characters of `text`, to the end of a sentence or word.
fn shorten(text: &str, most: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let Some((cut, _)) = text.char_indices().nth(most) else {
        return text;
    };
    let t = &text[..cut];
    if let Some(n) = t.rfind(". ").filter(|n| *n > most / 3) {
        return t[..=n].to_owned();
    }
    format!("{} …", &t[..t.rfind(' ').unwrap_or(cut)])
}

/// What stands round a page.
struct Frame<'a> {
    title: &'a str,
    description: &'a str,
    /// The page's own place below ADDRESS.
    path: &'a str,
    address: &'a str,
    /// The way up to the manuals' first page: `` or `../`.
    up: &'a str,
}

fn framed(f: &Frame, nav: &str, main: &str) -> String {
    let (title, about) = (escape(f.title), escape(f.description));
    let (up, address, path) = (f.up, escape(f.address), f.path);
    let class = if nav.is_empty() {
        " class=\"front\""
    } else {
        ""
    };
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
<title>{title}</title>\n<meta name=\"description\" content=\"{about}\">\n\
<meta name=\"color-scheme\" content=\"light dark\">\n\
<link rel=\"canonical\" href=\"{address}{path}\">\n\
<link rel=\"icon\" href=\"{up}icon.png\">\n<link rel=\"stylesheet\" href=\"{up}style.css\">\n\
<script src=\"{up}search.js\" data-up=\"{up}\" defer></script>\n</head>\n<body{class}>\n\
<a class=\"skip\" href=\"#main\">Skip to the text</a>\n<header>\n\
<a class=\"home\" href=\"{up}index.html\"><img src=\"{up}icon.png\" alt=\"\" width=\"32\" height=\"32\">\
<span>SplashCraft <b>Manuals</b></span></a>\n\
<form role=\"search\" hidden><input type=\"search\" aria-label=\"Search the manuals\" \
placeholder=\"Search all manuals\" autocomplete=\"off\" spellcheck=\"false\"></form>\n\
<a class=\"site\" href=\"{up}../\">About SplashCraft</a>\n</header>\n\
<div id=\"found\" role=\"region\" aria-label=\"Search results\" hidden></div>\n\
<div class=\"book\">\n{nav}<main id=\"main\">\n{main}</main>\n</div>\n</body>\n</html>\n"
    )
}

fn html_name(md: &str) -> String {
    md.strip_suffix(".md").unwrap_or(md).to_owned() + ".html"
}

/// The contents beside a page: the manual's pages, and the sections of this one.
fn contents(m: &Manual, here: usize, made: &Made) -> String {
    let name = title(&m.pages[0].text);
    let mut o = format!(
        "<nav aria-label=\"Contents\"><details open>\n<summary>Contents</summary>\n\
         <a class=\"manual\" href=\"index.html\"{}>{}</a>\n<ol>\n",
        if here == 0 {
            " aria-current=\"page\""
        } else {
            ""
        },
        escape(name)
    );
    for (i, p) in m.pages.iter().enumerate().skip(1) {
        let current = if i == here {
            " aria-current=\"page\""
        } else {
            ""
        };
        let _ = write!(
            o,
            "<li><a href=\"{}\"{current}>{}</a>",
            html_name(&p.name),
            escape(title(&p.text))
        );
        let parts: Vec<&Section> = made.sections.iter().filter(|s| s.level == 2).collect();
        if i == here && !parts.is_empty() {
            o.push_str("\n<ul>\n");
            for s in parts {
                let _ = writeln!(o, "<li><a href=\"#{}\">{}</a></li>", s.id, escape(&s.title));
            }
            o.push_str("</ul>");
        }
        o.push_str("</li>\n");
    }
    o.push_str("</ol>\n</details></nav>\n");
    o
}

/// The pages before and after.
fn turn(m: &Manual, here: usize) -> String {
    let mut o = String::from("<nav class=\"turn\" aria-label=\"Previous and next\">");
    let mut one = |i: Option<usize>, rel: &str, word: &str| {
        if let Some(p) = i.and_then(|i| m.pages.get(i)) {
            let _ = write!(
                o,
                "<a rel=\"{rel}\" href=\"{}\"><small>{word}</small> {}</a>",
                html_name(&p.name),
                escape(title(&p.text))
            );
        }
    };
    one(here.checked_sub(1), "prev", "Previous");
    one(Some(here + 1), "next", "Next");
    o.push_str("</nav>\n");
    o
}

/// The groups on the first page: a heading and its manuals' folders.
const GROUPS: [(&str, &[&str]); 4] = [
    ("ActionScript 3.0", &["as3-language", "as3-classes"]),
    ("ActionScript 1.0 and 2.0", &["as2-language", "as2-classes"]),
    ("Bytecode", &["avm1", "avm2"]),
    ("The authoring program", &["jsfl"]),
];

fn front(manuals: &[Manual]) -> String {
    let mut o = String::from(
        "<h1>Reference manuals for ActionScript, JSFL and the SWF player</h1>\n\
         <p class=\"lead\">The languages, their classes, and the bytecode underneath. Written for \
         SplashCraft from scratch, with examples that were compiled and played to check what they \
         say.</p>\n",
    );
    for (name, folders) in GROUPS {
        let _ = writeln!(o, "<section>\n<h2 id=\"{}\">{name}</h2>\n<dl>", slug(name));
        for m in folders
            .iter()
            .filter_map(|f| manuals.iter().find(|m| m.folder == *f))
        {
            let text = &m.pages[0].text;
            let _ = writeln!(
                o,
                "<dt><a href=\"{}/index.html\">{}</a></dt>\n<dd>{} <small>{} chapters</small></dd>",
                m.folder,
                escape(title(text)),
                escape(&shorten(&page(text).lead, 230)),
                m.pages.len() - 1
            );
        }
        o.push_str("</dl>\n</section>\n");
    }
    o
}

/// `text` as a string in JavaScript.
fn js(text: &str) -> String {
    let mut o = String::with_capacity(text.len() + 2);
    o.push('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => {
                o.push('\\');
                o.push(c);
            }
            c if (c as u32) < 0x20 => o.push(' '),
            // (So that no `</script>` or line separator can be in it.)
            '<' | '\u{2028}' | '\u{2029}' => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// The site's files, for a site at `address` (which ends in `/`): names and contents.
pub fn files(manuals: &[Manual], address: &str) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = vec![
        ("style.css".into(), STYLE.into()),
        ("search.js".into(), SCRIPT.into()),
        ("icon.png".into(), ICON.into()),
    ];
    let mut paths = vec![String::new()];
    let first = Frame {
        title: "ActionScript, JSFL and SWF bytecode reference manuals - SplashCraft",
        description: "Free reference manuals for ActionScript 1.0, 2.0 and 3.0, their classes, \
                      JSFL, and AVM1 and AVM2 bytecode, with tested examples.",
        path: "",
        address,
        up: "",
    };
    let main = front(manuals);
    out.push(("index.html".into(), framed(&first, "", &main).into()));
    // What the search reads: [page, manual, page's title, [[anchor, heading, text, names], ...]].
    let mut index = String::from("window.MANUALS=[\n");
    for m in manuals {
        let manual = title(&m.pages[0].text);
        for (i, p) in m.pages.iter().enumerate() {
            let made = page(&p.text);
            let name = title(&p.text);
            let path = format!("{}/{}", m.folder, html_name(&p.name));
            let full = if i == 0 {
                format!("{manual} - SplashCraft")
            } else {
                format!("{name} - {manual}")
            };
            let frame = Frame {
                title: &full,
                description: &shorten(&made.lead, 155),
                path: &path,
                address,
                up: "../",
            };
            let main = format!("<article>\n{}</article>\n{}", made.html, turn(m, i));
            let html = framed(&frame, &contents(m, i, &made), &main);
            let _ = write!(index, "[{},{},{},[", js(&path), js(manual), js(name));
            for s in &made.sections {
                let text = s.text.split_whitespace().collect::<Vec<_>>().join(" ");
                if s.title.is_empty() && text.is_empty() {
                    continue;
                }
                let id = if s.level == 1 { "" } else { &s.id };
                let _ = write!(
                    index,
                    "[{},{},{},{}],",
                    js(id),
                    js(&s.title),
                    js(&text),
                    js(&s.names.join(" "))
                );
            }
            index.push_str("]],\n");
            out.push((path.clone(), html.into()));
            paths.push(path);
        }
    }
    index.push_str("];\n");
    out.push(("words.js".into(), index.into()));
    let mut map = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    for p in paths {
        let _ = writeln!(map, "<url><loc>{}{p}</loc></url>", escape(address));
    }
    map.push_str("</urlset>\n");
    out.push(("sitemap.xml".into(), map.into()));
    out
}
