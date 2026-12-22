//! The script editor's Edit commands as legacy 5.5 does them: Balance Braces, Indent and Outdent
//! Code, the comment commands and Code Collapse's labels. Text has `\n` line ends; positions are
//! byte offsets, a selection `a..b` with `a <= b` (`a == b`: the cursor). Each command gives the
//! new text and the selection after it.

/// Balance Braces: the contents (without the brackets) of the innermost `()`, `[]` or `{}` pair
/// holding the selection, a pair whose contents are the selection already giving way to the next
/// one out. Brackets in strings and comments count too, as in legacy 5.5. `None` with no pair
/// around it (nothing is selected then).
pub fn balance(text: &str, a: usize, b: usize) -> Option<(usize, usize)> {
    let mut stack: Vec<(u8, usize)> = Vec::new();
    let mut best: Option<(usize, usize)> = None;
    for (i, c) in text.bytes().enumerate() {
        match c {
            b'(' | b'[' | b'{' => stack.push((c, i)),
            b')' | b']' | b'}' => {
                let open = match c {
                    b')' => b'(',
                    b']' => b'[',
                    _ => b'{',
                };
                // A stray closing bracket is passed over.
                if let Some(k) = stack.iter().rposition(|(o, _)| *o == open) {
                    let (_, o) = stack[k];
                    stack.truncate(k);
                    let inner = (o + 1, i);
                    if inner.0 <= a && b <= inner.1 && inner != (a, b) {
                        // The innermost: the latest opening bracket.
                        if best.is_none_or(|(s, _)| inner.0 > s) {
                            best = Some(inner);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    best
}

/// The lines (0-based, first and last) a selection touches: a selection ending at a line's
/// start leaves that line out.
fn lines_of(text: &str, a: usize, b: usize) -> (usize, usize) {
    let first = text[..a].matches('\n').count();
    let mut last = text[..b].matches('\n').count();
    if b > a && last > first && text[..b].ends_with('\n') {
        last -= 1;
    }
    (first, last)
}

/// The byte range of lines `first..=last`, with the last one's line end.
fn line_span(text: &str, first: usize, last: usize) -> (usize, usize) {
    let mut start = 0;
    let mut end = text.len();
    let mut line = 0;
    for (i, c) in text.bytes().enumerate() {
        if c == b'\n' {
            if line + 1 == first {
                start = i + 1;
            }
            if line == last {
                end = i + 1;
                break;
            }
            line += 1;
        }
    }
    if first == 0 {
        start = 0;
    }
    (start, end)
}

/// Indent Code (`more`, a tab before each line) or Outdent Code (a tab, or up to four spaces, off
/// each line) on the lines the selection touches (the cursor's line without one); those whole lines
/// are selected after it, line end included. (legacy 5.5's menu has the two names the wrong way
/// round; its keys, ⌘] adding and ⌘[ taking off, are these.)
pub fn indent(text: &str, a: usize, b: usize, more: bool) -> (String, usize, usize) {
    let (first, last) = lines_of(text, a, b);
    let mut out = String::with_capacity(text.len() + 8);
    for (i, line) in text.split_inclusive('\n').enumerate() {
        if i < first || i > last {
            out.push_str(line);
        } else if more {
            out.push('\t');
            out.push_str(line);
        } else if let Some(rest) = line.strip_prefix('\t') {
            out.push_str(rest);
        } else {
            let n = line.bytes().take(4).take_while(|&c| c == b' ').count();
            out.push_str(&line[n..]);
        }
    }
    // A last empty line (after a final line end) isn't in split_inclusive's lines.
    let (s, e) = line_span(&out, first, last);
    (out, s, e)
}

/// Apply // Comment: `//` at the selection's start (the cursor's place without one) and at
/// the start of each later line the selection reaches into; the selection then takes the
/// added `//`s in.
pub fn line_comment(text: &str, a: usize, b: usize) -> (String, usize, usize) {
    let mut at = vec![a];
    for (i, c) in text[a..b].bytes().enumerate() {
        if c == b'\n' && a + i + 1 < b {
            at.push(a + i + 1);
        }
    }
    let mut out = String::with_capacity(text.len() + 2 * at.len());
    let mut from = 0;
    for &p in &at {
        out.push_str(&text[from..p]);
        out.push_str("//");
        from = p;
    }
    out.push_str(&text[from..]);
    let end = b + 2 * at.len();
    if a == b {
        (out, a + 2, a + 2)
    } else {
        (out, a, end)
    }
}

/// Apply /**/ Comment: `/*` and `*/` around the selection, which takes them in; at a
/// cursor, `/**/` with the cursor inside.
pub fn block_comment(text: &str, a: usize, b: usize) -> (String, usize, usize) {
    let out = format!("{}/*{}*/{}", &text[..a], &text[a..b], &text[b..]);
    if a == b {
        (out, a + 2, a + 2)
    } else {
        (out, a, b + 4)
    }
}

/// Remove Comment: a block comment that is the selection (blanks around it aside) comes
/// off; otherwise the `//` at the selection's start (or just before the cursor, or opening
/// the first line's text) and those starting each later line it reaches into (at the line
/// start, or after its indentation).
pub fn remove_comment(text: &str, a: usize, b: usize) -> (String, usize, usize) {
    let sel = &text[a..b];
    let t = sel.trim();
    if t.len() >= 4 && t.starts_with("/*") && t.ends_with("*/") {
        let lead = sel.len() - sel.trim_start().len();
        let inner = &t[2..t.len() - 2];
        let out = format!(
            "{}{}{}{}",
            &text[..a],
            &sel[..lead],
            inner,
            &text[a + lead + t.len()..]
        );
        return (out, a, b - 4);
    }
    let mut cut: Vec<usize> = Vec::new();
    // The first line's.
    let line_start = text[..a].rfind('\n').map_or(0, |i| i + 1);
    if text[a..].starts_with("//") {
        cut.push(a);
    } else if a >= 2 && text[..a].ends_with("//") && a - 2 >= line_start {
        cut.push(a - 2);
    } else {
        let line = &text[line_start..];
        let n = line.len() - line.trim_start_matches([' ', '\t']).len();
        if line[n..].starts_with("//") {
            cut.push(line_start + n);
        }
    }
    // Later lines'.
    for (i, c) in text[a..b].bytes().enumerate() {
        let s = a + i + 1;
        if c == b'\n' && s < b {
            let line = &text[s..];
            let n = line.len() - line.trim_start_matches([' ', '\t']).len();
            if line.starts_with("//") {
                cut.push(s);
            } else if line[n..].starts_with("//") {
                cut.push(s + n);
            }
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for &p in &cut {
        out.push_str(&text[from..p]);
        from = p + 2;
    }
    out.push_str(&text[from..]);
    let shift = |p: usize| p - 2 * cut.iter().filter(|&&c| c + 2 <= p).count();
    let (na, nb) = (shift(a), shift(b).max(shift(a)));
    (out, na, nb)
}

/// What a collapsed region shows: its leading blanks (line ends included) as one space, then its
/// first six characters, then `...` (legacy 5.5: `"x[1]"...`, ` trace(...`, ` if (a)...`).
pub fn fold_label(region: &str) -> String {
    let rest = region.trim_start();
    let mut s = String::new();
    if rest.len() < region.len() {
        s.push(' ');
    }
    s.extend(
        rest.chars()
            .take(6)
            .map(|c| if c.is_whitespace() { ' ' } else { c }),
    );
    s.push_str("...");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str =
        "function f(a) {\n\tif (a) {\n\t\ttrace(\"x[1]\");\n\t}\n}\nvar b = [1, (2 + 3)];\n";

    /// The byte offset of line `l` (1-based), column `c`.
    fn at(l: usize, c: usize) -> usize {
        T.split_inclusive('\n')
            .take(l - 1)
            .map(str::len)
            .sum::<usize>()
            + c
    }

    /// `text` with the selection replaced by `@`, as the probe typed it.
    fn mark(text: &str, a: usize, b: usize) -> String {
        format!("{}@{}", &text[..a], &text[b..])
    }

    fn bal(times: usize, l: usize, c: usize) -> String {
        let (mut a, mut b) = (at(l, c), at(l, c));
        for _ in 0..times {
            if let Some(s) = balance(T, a, b) {
                (a, b) = s;
            }
        }
        mark(T, a, b)
    }

    /// The probe's results (results1.txt), line ends as `\n`.
    #[test]
    fn balance_as_legacy() {
        let ok = |times, l, c, want: &str| assert_eq!(bal(times, l, c), want, "{times} {l}:{c}");
        ok(
            1,
            3,
            8,
            "function f(a) {\n\tif (a) {\n\t\ttrace(@);\n\t}\n}\nvar b = [1, (2 + 3)];\n",
        );
        ok(
            2,
            3,
            8,
            "function f(a) {\n\tif (a) {@}\n}\nvar b = [1, (2 + 3)];\n",
        );
        ok(
            1,
            3,
            11,
            "function f(a) {\n\tif (a) {\n\t\ttrace(\"x[@]\");\n\t}\n}\nvar b = [1, (2 + 3)];\n",
        );
        ok(
            1,
            6,
            14,
            "function f(a) {\n\tif (a) {\n\t\ttrace(\"x[1]\");\n\t}\n}\nvar b = [1, (@)];\n",
        );
        ok(
            2,
            6,
            14,
            "function f(a) {\n\tif (a) {\n\t\ttrace(\"x[1]\");\n\t}\n}\nvar b = [@];\n",
        );
        ok(
            1,
            6,
            0,
            "function f(a) {\n\tif (a) {\n\t\ttrace(\"x[1]\");\n\t}\n}\n@var b = [1, (2 + 3)];\n",
        );
        ok(
            1,
            3,
            7,
            "function f(a) {\n\tif (a) {@}\n}\nvar b = [1, (2 + 3)];\n",
        );
        ok(
            1,
            2,
            9,
            "function f(a) {\n\tif (a) {@}\n}\nvar b = [1, (2 + 3)];\n",
        );
        ok(4, 3, 8, "function f(a) {@}\nvar b = [1, (2 + 3)];\n");
    }

    /// results1/2/4.txt: legacy 5.5's "Outdent Code" (here Indent) and "Indent Code" (here
    /// Outdent), and what is selected after.
    #[test]
    fn indent_as_legacy() {
        let c = at(3, 4);
        let (t, a, b) = indent(T, c, c, true);
        assert!(t.contains("\n\t\t\ttrace("));
        assert_eq!(
            mark(&t, a, b),
            "function f(a) {\n\tif (a) {\n@\t}\n}\nvar b = [1, (2 + 3)];\n"
        );
        let (t, ..) = indent(T, c, c, false);
        assert!(t.contains("\n\ttrace("));
        // Line 6 col 4: a tab more; outdent of an unindented line changes nothing.
        let (t, ..) = indent(T, at(6, 4), at(6, 4), true);
        assert!(t.ends_with("}\n\tvar b = [1, (2 + 3)];\n"));
        assert_eq!(indent(T, at(1, 3), at(1, 3), false).0, T);
        // Select All.
        let (t, a, b) = indent(T, 0, T.len(), true);
        assert_eq!(
            t,
            "\tfunction f(a) {\n\t\tif (a) {\n\t\t\ttrace(\"x[1]\");\n\t\t}\n\t}\n\tvar b = [1, (2 + 3)];\n"
        );
        assert_eq!(mark(&t, a, b), "@");
        assert_eq!(
            indent(T, 0, T.len(), false).0,
            "function f(a) {\nif (a) {\n\ttrace(\"x[1]\");\n}\n}\nvar b = [1, (2 + 3)];\n"
        );
        // The if block's contents (Balance twice): lines 2 to 4.
        let (sa, sb) = balance(T, at(3, 8), at(3, 8)).unwrap();
        let (sa, sb) = balance(T, sa, sb).unwrap();
        let (t, a, b) = indent(T, sa, sb, true);
        assert_eq!(
            t,
            "function f(a) {\n\t\tif (a) {\n\t\t\ttrace(\"x[1]\");\n\t\t}\n}\nvar b = [1, (2 + 3)];\n"
        );
        assert_eq!(
            mark(&t, a, b),
            "function f(a) {\n@}\nvar b = [1, (2 + 3)];\n"
        );
    }

    /// results1/4/5.txt.
    #[test]
    fn comments_as_legacy() {
        // At the cursor.
        let c = at(3, 4);
        let (t, a, b) = line_comment(T, c, c);
        assert_eq!(mark(&t, a, b), T.replace("\t\ttrace", "\t\ttr//@ace"));
        let (t, a, b) = block_comment(T, c, c);
        assert_eq!(mark(&t, a, b), T.replace("\t\ttrace", "\t\ttr/*@*/ace"));
        // Removing them again: the `//` before the cursor goes; an empty `/**/` stays.
        let (t1, a1, b1) = line_comment(T, c, c);
        assert_eq!(remove_comment(&t1, a1, b1).0, T);
        let (t2, a2, b2) = block_comment(T, c, c);
        assert_eq!(remove_comment(&t2, a2, b2).0, t2);
        // Select All: every line at column 0; Remove Comment takes them off.
        let (t, a, b) = line_comment(T, 0, T.len());
        assert_eq!(
            t,
            "//function f(a) {\n//\tif (a) {\n//\t\ttrace(\"x[1]\");\n//\t}\n//}\n//var b = [1, (2 + 3)];\n"
        );
        assert_eq!(remove_comment(&t, 0, t.len()).0, T);
        assert_eq!((a, b), (0, t.len()));
        // The function's contents (Balance twice from line 3 col 4).
        let (sa, sb) = balance(T, at(3, 4), at(3, 4)).unwrap();
        let (sa, sb) = balance(T, sa, sb).unwrap();
        let (t, a, b) = line_comment(T, sa, sb);
        assert_eq!(
            t,
            "function f(a) {//\n//\tif (a) {\n//\t\ttrace(\"x[1]\");\n//\t}\n}\nvar b = [1, (2 + 3)];\n"
        );
        assert_eq!(mark(&t, a, b), "function f(a) {@}\nvar b = [1, (2 + 3)];\n");
        assert_eq!(remove_comment(&t, a, b).0, T);
        // trace()'s contents.
        let (sa, sb) = balance(T, at(3, 8), at(3, 8)).unwrap();
        let (t, a, b) = line_comment(T, sa, sb);
        assert_eq!(t, T.replace("trace(\"", "trace(//\""));
        assert_eq!(mark(&t, a, b), T.replace("\"x[1]\"", "@"));
        let (t, a, b) = block_comment(T, sa, sb);
        assert_eq!(t, T.replace("(\"x[1]\")", "(/*\"x[1]\"*/)"));
        assert_eq!(mark(&t, a, b), T.replace("\"x[1]\"", "@"));
        assert_eq!(remove_comment(&t, a, b).0, T);
        // The Actions panel probe's case: the cursor after a line's tabs.
        assert_eq!(line_comment("\t\ttrace(1);", 2, 2).0, "\t\t//trace(1);");
    }

    #[test]
    fn labels_as_legacy() {
        assert_eq!(fold_label("\"x[1]\""), "\"x[1]\"...");
        assert_eq!(fold_label("\n\t\ttrace(\"x[1]\");\n\t"), " trace(...");
        assert_eq!(
            fold_label("\n\tif (a) {\n\t\ttrace(\"x[1]\");\n\t}\n"),
            " if (a)..."
        );
    }
}
