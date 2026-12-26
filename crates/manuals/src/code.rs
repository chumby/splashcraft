//! The examples' colours on the web: comments, strings, keywords and the names of classes, as
//! `<span class="c|s|k|n">`.

const SCRIPT: &[&str] = &[
    "break",
    "case",
    "catch",
    "class",
    "continue",
    "default",
    "delete",
    "do",
    "dynamic",
    "else",
    "extends",
    "finally",
    "for",
    "function",
    "get",
    "if",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "new",
    "private",
    "public",
    "return",
    "set",
    "static",
    "switch",
    "throw",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "#include",
    "#initclip",
    "#endinitclip",
];
const AS2: &[&str] = &["intrinsic", "on", "onClipEvent"];
const AS3: &[&str] = &[
    "as",
    "const",
    "each",
    "final",
    "include",
    "internal",
    "is",
    "namespace",
    "native",
    "override",
    "package",
    "protected",
    "use",
];
const VALUES: &[&str] = &[
    "this",
    "super",
    "true",
    "false",
    "null",
    "undefined",
    "NaN",
    "Infinity",
];

pub fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
}

fn span(class: &str, text: &str, out: &mut String) {
    if class.is_empty() {
        return escape(text, out);
    }
    out.push_str("<span class=\"");
    out.push_str(class);
    out.push_str("\">");
    escape(text, out);
    out.push_str("</span>");
}

/// `text` as HTML, coloured if `lang` is one of the manuals' languages.
pub fn html(lang: &str, text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    match lang {
        "as" | "as3" | "jsfl" => script(lang, text, &mut out),
        "avm1" | "avm2" => listing(text, &mut out),
        _ => escape(text, &mut out),
    }
    out
}

/// Where the string that begins at `from` ends: after its other quote, or at the line's end.
fn string_end(text: &str, from: usize) -> usize {
    let quote = text.as_bytes()[from];
    let mut skip = false;
    for (i, c) in text[from + 1..].char_indices() {
        let at = from + 1 + i;
        match c {
            _ if skip => skip = false,
            '\\' => skip = true,
            '\n' => return at,
            c if c as u32 == u32::from(quote) => return at + 1,
            _ => {}
        }
    }
    text.len()
}

/// The end of the run of characters from `from` on that are `yes`.
fn run_end(text: &str, from: usize, yes: impl Fn(char) -> bool) -> usize {
    text[from..]
        .find(|c| !yes(c))
        .map_or(text.len(), |n| from + n)
}

fn script(lang: &str, text: &str, out: &mut String) {
    let more = match lang {
        "as" => AS2,
        "as3" => AS3,
        _ => &["const", "let"],
    };
    let mut i = 0;
    while let Some(c) = text[i..].chars().next() {
        let rest = &text[i..];
        let (end, class) = if rest.starts_with("//") {
            (run_end(text, i, |c| c != '\n'), "c")
        } else if let Some(inside) = rest.strip_prefix("/*") {
            let end = inside.find("*/").map_or(text.len(), |n| i + n + 4);
            (end, "c")
        } else if c == '"' || c == '\'' {
            (string_end(text, i), "s")
        } else if c.is_alphabetic() || matches!(c, '_' | '$' | '#') {
            let end = run_end(text, i + c.len_utf8(), |c| {
                c.is_alphanumeric() || c == '_' || c == '$'
            });
            let word = &text[i..end];
            // After a dot it is a member, whatever its name.
            let member = text[..i].ends_with('.');
            let class = if member {
                ""
            } else if SCRIPT.contains(&word) || more.contains(&word) {
                "k"
            } else if VALUES.contains(&word) || c.is_uppercase() && word.len() > 1 {
                "n"
            } else {
                ""
            };
            (end, class)
        } else if c.is_ascii_digit() {
            // (So that the letters of `0xFF` and `1e5` aren't words.)
            (run_end(text, i, |c| c.is_ascii_alphanumeric()), "")
        } else {
            (i + c.len_utf8(), "")
        };
        span(class, &text[i..end], out);
        i = end;
    }
}

fn listing(text: &str, out: &mut String) {
    // Whether the line's first word is still to come: a directive, a label or an instruction.
    let mut first = true;
    let mut i = 0;
    while let Some(c) = text[i..].chars().next() {
        let (end, class) = if c == ';' {
            (run_end(text, i, |c| c != '\n'), "c")
        } else if c == '"' {
            (string_end(text, i), "s")
        } else if c.is_alphabetic() || c == '.' || c == '_' {
            let end = run_end(text, i + c.len_utf8(), |c| {
                c.is_alphanumeric() || matches!(c, '.' | '_' | '$')
            });
            let label = first && text[end..].starts_with(':');
            let class = match (first, label) {
                (true, true) => "n",
                (true, false) => "k",
                _ => "",
            };
            first = false;
            (end, class)
        } else {
            first = c == '\n' || first && c.is_whitespace();
            (i + c.len_utf8(), "")
        };
        span(class, &text[i..end], out);
        i = end;
    }
}

#[cfg(test)]
mod tests {
    use super::html;

    #[test]
    fn colours() {
        assert_eq!(
            html("as", "var a = \"x\\\"<\"; // c\nobj.in(Math)"),
            "<span class=\"k\">var</span> a = <span class=\"s\">&quot;x\\&quot;&lt;&quot;</span>; \
             <span class=\"c\">// c</span>\nobj.in(<span class=\"n\">Math</span>)"
        );
        assert_eq!(
            html("avm1", "L1:\n  Push \"é\" ; no"),
            "<span class=\"n\">L1</span>:\n  <span class=\"k\">Push</span> \
             <span class=\"s\">&quot;é&quot;</span> <span class=\"c\">; no</span>"
        );
        // Not ended.
        assert_eq!(html("as3", "/* é"), "<span class=\"c\">/* é</span>");
        assert_eq!(html("as3", "'é\\"), "<span class=\"s\">'é\\</span>");
        assert_eq!(html("text", "a < b"), "a &lt; b");
    }
}
