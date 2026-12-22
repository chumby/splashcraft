use crate::avm2::function::display_function;
use crate::avm2::method::Method;
use crate::string::{AvmString, WString};
use gc_arena::Collect;

/// The maximum number of frames kept in a captured stack trace.
///
/// Flash Player keeps only the innermost frames.
const MAX_CAPTURED_FRAMES: usize = 64;

/// A method being run, and where in its source it is (debug SWFs' `debugfile` and
/// `debugline`; SplashCraft: shown as the authoring tool's player shows them).
#[derive(Collect, Clone)]
#[collect(no_drop)]
struct Frame<'gc> {
    method: Method<'gc>,
    file: Option<AvmString<'gc>>,
    line: u32,
}

#[derive(Collect, Clone)]
#[collect(no_drop)]
pub struct CallStack<'gc> {
    stack: Vec<Frame<'gc>>,
}

impl<'gc> CallStack<'gc> {
    pub fn new() -> Self {
        Self { stack: Vec::new() }
    }

    pub fn push(&mut self, method: Method<'gc>) {
        self.stack.push(Frame {
            method,
            file: None,
            line: 0,
        })
    }

    /// The source file of the method being run (`debugfile`).
    pub fn set_file(&mut self, file: AvmString<'gc>) {
        if let Some(f) = self.stack.last_mut() {
            f.file = Some(file);
        }
    }

    /// The source line of the method being run (`debugline`).
    pub fn set_line(&mut self, line: u32) {
        if let Some(f) = self.stack.last_mut() {
            f.line = line;
        }
    }

    pub fn pop(&mut self) {
        self.stack.pop();
    }

    /// SplashCraft: this stack without its innermost frames from the player's own classes
    /// (where a builtin constructor was called from, as the authoring tool's player shows).
    pub fn without_player_frames(mut self, avm2: &crate::avm2::Avm2<'gc>) -> Self {
        while self.stack.last().is_some_and(|f| {
            f.method
                .translation_unit()
                .domain()
                .is_playerglobals_domain(avm2)
        }) {
            self.stack.pop();
        }
        self
    }

    pub fn is_empty_stack(&self) -> bool {
        self.stack.is_empty()
    }

    /// Returns a copy of this call stack, limited to its innermost frames.
    pub fn capture(&self) -> Self {
        let start = self.stack.len().saturating_sub(MAX_CAPTURED_FRAMES);
        Self {
            stack: self.stack[start..].to_vec(),
        }
    }

    pub fn display(&self, output: &mut WString) {
        for frame in self.stack.iter().rev() {
            let method = &frame.method;
            output.push_utf8("\n\tat ");

            let bound_class = method.bound_class();

            let is_global_init = bound_class.is_some_and(|c| {
                // If the class is a script `global` class and its instance
                // initializer is this method, then this is a script initializer
                c.is_script_traits() && c.instance_init() == Some(*method)
            });

            // Special-case the printed message for script initializers
            if is_global_init {
                output.push_utf8("global$init()");
            } else {
                display_function(output, *method);
            }
            // `[file:line]`: a class file's `path;package;File.as` as its path.
            if let Some(file) = frame.file {
                output.push_char('[');
                let file = file.to_utf8_lossy();
                let parts: Vec<&str> = file.split(';').filter(|p| !p.is_empty()).collect();
                output.push_utf8(&parts.join("/"));
                output.push_utf8(&format!(":{}]", frame.line));
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }
}

impl Default for CallStack<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for CallStack<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut output = WString::new();
        self.display(&mut output);
        write!(f, "{output}")
    }
}
