//! Nothing the program shows or writes says "oracle": the development notes' word for the
//! program SplashCraft is compared with.

/// The string literals of Rust source `s` (comments left out), each with its line.
fn literals(s: &str) -> Vec<(usize, String)> {
    let c: Vec<char> = s.chars().collect();
    let (mut out, mut i, mut line) = (Vec::new(), 0, 1);
    while i < c.len() {
        let next = c.get(i + 1);
        if c[i] == '/' && next == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
        } else if c[i] == '/' && next == Some(&'*') {
            while i < c.len() && !(c[i] == '*' && c.get(i + 1) == Some(&'/')) {
                line += usize::from(c[i] == '\n');
                i += 1;
            }
            i += 2;
        } else if c[i] == '\'' {
            // A character; else a lifetime.
            i += match (next, c.get(i + 2)) {
                (Some('\\'), _) => c[i + 3..].iter().position(|x| *x == '\'').unwrap_or(0) + 4,
                (_, Some('\'')) => 3,
                _ => 1,
            };
        } else if c[i] == '"' {
            // Raw when `r`, then any `#`, come before it.
            let hashes = c[..i].iter().rev().take_while(|x| **x == '#').count();
            let raw = i > hashes && c[i - hashes - 1] == 'r';
            let (at, start) = (line, i + 1);
            i += 1;
            while i < c.len() {
                if !raw && c[i] == '\\' {
                    line += usize::from(c.get(i + 1) == Some(&'\n'));
                    i += 2;
                    continue;
                }
                let end = !raw || (c.iter().skip(i + 1).take(hashes)).all(|x| *x == '#');
                if c[i] == '"' && end {
                    break;
                }
                line += usize::from(c[i] == '\n');
                i += 1;
            }
            out.push((at, c[start..i.min(c.len())].iter().collect()));
            i += 1;
        } else {
            line += usize::from(c[i] == '\n');
            i += 1;
        }
    }
    out
}

#[test]
fn literals_are_found() {
    let s =
        "// \"no\"\nlet a = \"x \\\" y\"; let b = '\"'; /* \"no\" */\nf(r#\"q \"z\" \"#, \"w\");";
    let want = [(2, "x \\\" y"), (3, "q \"z\" "), (3, "w")];
    assert_eq!(literals(s), want.map(|(n, t)| (n, t.to_owned())));
}
