//! Syntax diagnostics, recorded the way ASC's `Context.localizedError` reports them.

use crate::errors;
use crate::input::InputBuffer;

/// ASC would have thrown an exception here (a null dereference, a bad cast, or a string index
/// out of range in the scanner). Propagated with `?` up to where ASC catches it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Abort;

pub type PR<V> = Result<V, Abort>;

/// One syntax error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxError {
    /// The unit the error is in (differs from the parsed unit for `include`d files).
    pub origin: String,
    /// UTF-16 offset in that unit.
    pub pos: i32,
    /// 1-based.
    pub line: u32,
    /// 1-based, in UTF-16 units.
    pub column: u32,
    /// ASC/Flex error code.
    pub code: u32,
    /// The message with its arguments filled in, without the `[Compiler] Error #NNNN:` prefix.
    pub message: String,
}

/// Collects errors. `error_count` also counts errors from earlier units of the same compile,
/// because some ASC parser decisions depend on whether any error has been reported yet.
#[derive(Debug, Default)]
pub struct Sink {
    pub errors: Vec<SyntaxError>,
    pub error_count: usize,
    pub origin: String,
}

/// ASC `Context.replaceStringArg`, applied once per argument, then the remainder appended.
pub fn format_message(template: &str, args: &[&str]) -> String {
    let t: Vec<char> = template.chars().collect();
    let mut out = String::new();
    let mut loc: Option<usize> = Some(0);
    for arg in args {
        let Some(start) = loc else { break };
        match t[start.min(t.len())..].iter().position(|&c| c == '%') {
            Some(off) => {
                let subst = start + off;
                out.extend(&t[start..subst]);
                out.push_str(arg);
                loc = Some(subst + 2);
            }
            None => {
                out.extend(&t[start.min(t.len())..]);
                loc = None;
            }
        }
    }
    if let Some(start) = loc
        && start < t.len()
    {
        out.extend(&t[start..]);
    }
    out
}

impl Sink {
    pub fn new(origin: &str, prior_errors: usize) -> Sink {
        Sink { errors: Vec::new(), error_count: prior_errors, origin: origin.to_string() }
    }

    /// Record error `code` at source position `pos` of `input`. `args` fill the `%s` slots in
    /// order; pass as many as the ASC call site does (missing ones are left as written).
    pub fn error_at(&mut self, input: &mut InputBuffer, pos: i32, code: u32, args: &[&str]) {
        let template = errors::message(code).unwrap_or("");
        let message = format_message(template, args);
        let line = input.line(pos);
        let column = input.col(pos);
        self.errors.push(SyntaxError { origin: self.origin.clone(), pos, line, column, code, message });
        self.error_count += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_args_like_asc() {
        assert_eq!(format_message("expecting %s before %s.", &["a", "b"]), "expecting a before b.");
        assert_eq!(format_message("expecting %s before %s.", &["a"]), "expecting a before %s.");
        assert_eq!(format_message("no args.", &["a", "b"]), "no args.");
    }
}
