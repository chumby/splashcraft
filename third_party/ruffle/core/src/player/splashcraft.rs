//! What an authoring tool's test player needs (SplashCraft's Test Movie window): the root
//! timeline's frames and controls, playing without looping, a simulated download, and the
//! Debug menu's List Objects and List Variables in the authoring tool's format.

use super::Player;
use crate::avm1::{Activation, ActivationIdentifier, Object, Value};
use crate::context::UpdateContext;
use crate::display_object::{
    BoundsMode, DisplayObject, GotoInfo, MovieClip, StopOrPlay, TDisplayObject,
    TDisplayObjectContainer,
};
use crate::string::AvmString;
use ruffle_render::matrix::Matrix;
use std::fmt::Write;
use std::hash::{DefaultHasher, Hash, Hasher};

/// The movie's right-click menu where the pointer is: its items (as
/// [`Player::prepare_context_menu`] gives them; [`Player::run_context_menu_callback`] runs
/// one by its place) with their kinds, and the player's built-in items allowed (`None`: a
/// text field's menu).
#[derive(Clone)]
pub struct SplashCraftMenu {
    pub items: Vec<crate::ContextMenuItem>,
    pub kinds: Vec<crate::context_menu::SplashCraftMenuKind>,
    pub builtins: Option<crate::context_menu::BuiltInItemFlags>,
}

/// Something the player draws, for Show Redraw Regions: what it is, where, and how it looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplashCraftDrawn {
    /// The display object (its address while it lives).
    pub id: usize,
    /// Its content's bounds on the stage, in the viewport's pixels: x min, y min, x max,
    /// y max.
    pub bounds: [f64; 4],
    /// Its transform, colour, blend and content: a change here redraws it.
    pub look: u64,
}

/// The player's settings for an authoring tool.
#[derive(Default)]
pub(super) struct State {
    /// The root timeline stops on its last frame instead of looping.
    no_loop: bool,
}

/// The root timeline's frames.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SplashCraftFrames {
    /// The current frame, from 1.
    pub current: u16,
    /// The frames the SWF's header declares.
    pub total: u16,
    /// The frames preloaded so far.
    pub loaded: u16,
    pub playing: bool,
    /// Whether the whole SWF has been preloaded.
    pub complete: bool,
}

fn root_clip<'gc>(context: &UpdateContext<'gc>) -> Option<MovieClip<'gc>> {
    context
        .stage
        .root_clip()
        .and_then(|root| root.as_movie_clip())
}

impl Player {
    /// Whether the root timeline loops (the default) or stops on its last frame.
    pub fn splashcraft_set_loop(&mut self, on: bool) {
        self.splashcraft.no_loop = !on;
    }

    /// A rectangle of the stage (x, y, width, height) in the viewport's pixels.
    pub fn splashcraft_stage_to_viewport(&mut self, r: [f64; 4]) -> [f64; 4] {
        let m = self.mutate_with_update_context(|context| context.stage.view_matrix());
        let a = m * swf::Point::from_pixels(r[0], r[1]);
        let b = m * swf::Point::from_pixels(r[0] + r[2], r[1] + r[3]);
        let (x, y) = (a.x.to_pixels(), a.y.to_pixels());
        [x, y, b.x.to_pixels() - x, b.y.to_pixels() - y]
    }

    /// The root timeline's frames, once the movie has a root.
    pub fn splashcraft_frames(&mut self) -> Option<SplashCraftFrames> {
        self.mutate_with_update_context(|context| {
            root_clip(context).map(|mc| SplashCraftFrames {
                current: mc.current_frame(),
                total: mc.header_frames(),
                loaded: mc.frames_loaded().max(0) as u16,
                playing: mc.playing(),
                complete: mc.fully_preloaded(),
            })
        })
    }

    /// Plays or stops the root timeline (Control ▸ Play).
    pub fn splashcraft_play(&mut self, play: bool) {
        self.mutate_with_update_context(|context| {
            if let Some(mc) = root_clip(context) {
                if play {
                    mc.play();
                } else {
                    mc.stop(context);
                }
            }
        });
        self.needs_render = true;
    }

    /// The root timeline to frame 1, stopped (Control ▸ Rewind).
    pub fn splashcraft_rewind(&mut self) {
        self.mutate_with_update_context(|context| {
            Self::rewind_root_movie(context);
            Self::run_actions(context);
        });
        self.needs_render = true;
    }

    /// The root timeline one frame on or back, stopped (Control ▸ Step Forward/Backward One
    /// Frame).
    pub fn splashcraft_step(&mut self, forward: bool) {
        self.mutate_with_update_context(|context| {
            if forward {
                Self::forward_root_movie(context);
            } else {
                Self::back_root_movie(context);
            }
            Self::run_actions(context);
        });
        self.needs_render = true;
    }

    /// The root timeline to `frame` (from 1), stopped, its frame scripts run: a SWF's frames
    /// drawn one by one (SplashCraft's SWF Contents panel and `splashcraft-cli extract`).
    pub fn splashcraft_goto(&mut self, frame: u16) {
        self.mutate_with_update_context(|context| {
            if let Some(mc) = root_clip(context) {
                mc.goto_frame(
                    context,
                    GotoInfo {
                        frame,
                        stop_or_play: StopOrPlay::Stop,
                    },
                );
            }
            Self::run_actions(context);
        });
        self.needs_render = true;
    }

    /// How much of the SWF has arrived, as an offset into its data after the header; `None`
    /// when all of it has (View ▸ Simulate Download).
    pub fn splashcraft_set_byte_cap(&mut self, cap: Option<u64>) {
        self.mutate_with_update_context(|context| {
            if let Some(mc) = root_clip(context) {
                mc.set_byte_cap(cap);
            }
        });
    }

    /// Stops the root timeline on its last frame when it doesn't loop; called before each
    /// frame runs.
    pub(super) fn splashcraft_before_frame(&mut self) {
        if !self.splashcraft.no_loop {
            return;
        }
        self.mutate_with_update_context(|context| {
            if let Some(mc) = root_clip(context) {
                let last = mc.frames_loaded().max(0) as u16;
                if mc.playing() && mc.fully_preloaded() && last > 1 && mc.current_frame() >= last {
                    mc.stop(context);
                }
            }
        });
    }

    /// The right-click menu at the pointer (the movie's `menuSelect` runs): see
    /// [`SplashCraftMenu`].
    pub fn splashcraft_context_menu(&mut self) -> SplashCraftMenu {
        let items = self.prepare_context_menu();
        self.mutate_with_update_context(|context| match context.current_context_menu.as_ref() {
            Some(m) => SplashCraftMenu {
                items,
                kinds: m.splashcraft_kinds(),
                builtins: m.splashcraft_builtins(),
            },
            None => SplashCraftMenu {
                items,
                kinds: Vec::new(),
                builtins: None,
            },
        })
    }

    /// Show Redraw Regions: everything drawn, depth first, with its bounds on the viewport and
    /// how it looks (compare two frames' lists for what changed).
    pub fn splashcraft_drawn(&mut self) -> Vec<SplashCraftDrawn> {
        self.mutate_with_update_context(|context| {
            let view = context.stage.view_matrix();
            let mut out = Vec::new();
            for level in context.stage.iter_render_list() {
                drawn(level, view, 0, &mut out);
            }
            out
        })
    }

    /// Debug ▸ List Objects: every level's display list, depth first, as the authoring tool
    /// prints it (the Output panel's text, starting with an empty line).
    pub fn splashcraft_list_objects(&mut self) -> String {
        self.mutate_with_update_context(|context| {
            let mut out = String::from("\n");
            for level in context.stage.iter_render_list() {
                let frame = level.as_movie_clip().map_or(1, |mc| mc.current_frame());
                let _ = writeln!(out, "Level #{}: Frame={frame}", level.depth());
                let path = format!("_level{}", level.depth());
                if let Some(c) = level.as_container() {
                    for child in c.iter_render_list() {
                        list_object(child, &path, 1, &mut out);
                    }
                }
            }
            out
        })
    }

    /// Debug ▸ List Variables: every level's ActionScript 1/2 variables and then those of
    /// its clips, buttons and text fields, depth first, as the authoring tool prints them.
    /// An ActionScript 3.0 movie lists only `$version`.
    pub fn splashcraft_list_variables(&mut self) -> String {
        self.mutate_with_update_context(|context| {
            let mut out = String::from("\n");
            let levels: Vec<_> = context.stage.iter_render_list().collect();
            for level in levels {
                let _ = writeln!(out, "Level #{}:", level.depth());
                let path = format!("_level{}", level.depth());
                let Some(object) = level.object1() else {
                    let version = context.system.get_version_string(context.player_version);
                    let _ = writeln!(out, "Variable {path}.$version = \"{version}\"");
                    continue;
                };
                let mut activation = Activation::from_nothing(
                    context,
                    ActivationIdentifier::root("[List Variables]"),
                    level,
                );
                let mut dumper = Dumper::default();
                dumper.variables(&path, object, &mut activation);
                if let Some(c) = level.as_container() {
                    for child in c.iter_render_list() {
                        dumper.display_object(child, &path, &mut activation);
                    }
                }
                out.push_str(&dumper.out);
            }
            out
        })
    }
}

/// The instance name the authoring tool shows: the object's name.
fn name_of(object: DisplayObject<'_>) -> String {
    object.name().map(|n| n.to_string()).unwrap_or_default()
}

/// `"` and `\` escaped as the authoring tool prints strings.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

/// A text field's variable as a target path: relative names are taken from its parent.
fn variable_path(variable: &str, parent: &str) -> String {
    if variable.is_empty() || variable.starts_with('_') || variable.contains(['.', '/', ':']) {
        variable.to_owned()
    } else {
        format!("{parent}.{variable}")
    }
}

fn list_object(object: DisplayObject<'_>, parent: &str, depth: usize, out: &mut String) {
    let indent = "  ".repeat(depth);
    let path = format!("{parent}.{}", name_of(object));
    match object {
        DisplayObject::MovieClip(mc) => {
            let _ = writeln!(
                out,
                "{indent}Movie Clip: Frame={} Target=\"{path}\"",
                mc.current_frame()
            );
        }
        DisplayObject::Avm1Button(_) | DisplayObject::Avm2Button(_) => {
            let _ = writeln!(out, "{indent}Button: Target=\"{path}\"");
        }
        DisplayObject::EditText(et) => {
            let variable = et
                .variable()
                .map(|v| variable_path(&v.to_string(), parent))
                .unwrap_or_default();
            let _ = write!(
                out,
                "{indent}Edit Text: Target=\"{path}\" Variable={variable} Visible={} Text = ",
                object.visible()
            );
            // The value comes in pieces of 80 characters, each after the first on a line
            // of its own; its opening quote is missing, as in the authoring tool.
            let text: Vec<char> = et.html_text().to_string().chars().collect();
            for (i, piece) in text.chunks(80).enumerate() {
                if i > 0 {
                    let _ = write!(out, "\n{indent}  ");
                }
                out.push_str(&escape(&piece.iter().collect::<String>()));
            }
            out.push_str("\"\n");
        }
        DisplayObject::Text(_) => {
            let _ = writeln!(out, "{indent}Text:");
        }
        DisplayObject::Video(_) => {
            let _ = writeln!(out, "{indent}Video: Target=\"{path}\"");
        }
        DisplayObject::LoaderDisplay(_) => {}
        _ => {
            let _ = writeln!(out, "{indent}Shape:");
        }
    }
    let inner = if matches!(object, DisplayObject::LoaderDisplay(_)) {
        depth
    } else {
        depth + 1
    };
    if let Some(c) = object.as_container() {
        for child in c.iter_render_list() {
            list_object(child, &path, inner, out);
        }
    }
}

/// An object's enumerable keys in the order they were made (enumerating gives the newest
/// first).
fn keys_in_creation_order<'gc>(
    o: Object<'gc>,
    activation: &mut Activation<'_, 'gc>,
) -> Vec<AvmString<'gc>> {
    let mut keys = o.get_keys(activation, false);
    keys.reverse();
    keys
}

/// The variable lister: objects already printed, and the text so far.
#[derive(Default)]
struct Dumper {
    seen: Vec<*const crate::avm1::ObjectPtr>,
    out: String,
}

/// A text field's properties in the order the authoring tool lists them.
const TEXT_FIELD_PROPERTIES: &[&str] = &[
    "bottomScroll",
    "borderColor",
    "gridFitType",
    "htmlText",
    "filters",
    "textHeight",
    "password",
    "embedFonts",
    "mouseWheelEnabled",
    "textColor",
    "multiline",
    "thickness",
    "backgroundColor",
    "condenseWhite",
    "variable",
    "restrict",
    "selectable",
    "type",
    "text",
    "sharpness",
    "background",
    "hscroll",
    "antiAliasType",
    "maxhscroll",
    "styleSheet",
    "tabIndex",
    "autoSize",
    "maxscroll",
    "length",
    "textWidth",
    "html",
    "wordWrap",
    "maxChars",
    "scroll",
    "border",
];

/// The getter/setter properties listed for a button.
const BUTTON_PROPERTIES: &[&str] = &[
    "scale9Grid",
    "filters",
    "cacheAsBitmap",
    "blendMode",
    "tabIndex",
];

impl Dumper {
    /// `Variable <path>.<name> = <value>` for each variable stored on `object` (not its
    /// children's names), in the order they were made.
    fn variables<'gc>(
        &mut self,
        path: &str,
        object: Object<'gc>,
        activation: &mut Activation<'_, 'gc>,
    ) {
        let this = object.as_display_object();
        for key in keys_in_creation_order(object, activation) {
            let Some(value) = object.get_local_stored(key, activation) else {
                continue;
            };
            // A child clip's name isn't a variable.
            let child = match value {
                Value::Object(o) => o.as_display_object(),
                Value::MovieClip(_) => value
                    .coerce_to_object(activation)
                    .ok()
                    .flatten()
                    .and_then(|o| o.as_display_object()),
                _ => None,
            };
            if let (Some(child), Some(this)) = (child, this)
                && child
                    .parent()
                    .is_some_and(|p| DisplayObject::ptr_eq(p, this))
                && child.name().is_some_and(|n| n == key)
            {
                continue;
            }
            let _ = write!(self.out, "Variable {path}.{key} = ");
            self.value(value, 1, activation);
            self.out.push('\n');
        }
    }

    /// The section of a clip, button or text field, then its children's.
    fn display_object<'gc>(
        &mut self,
        object: DisplayObject<'gc>,
        parent: &str,
        activation: &mut Activation<'_, 'gc>,
    ) {
        let path = format!("{parent}.{}", name_of(object));
        match object {
            DisplayObject::MovieClip(_) => {
                let _ = writeln!(self.out, "Movie Clip: Target=\"{path}\"");
                if let Some(o) = object.object1() {
                    self.variables(&path, o, activation);
                }
            }
            DisplayObject::Avm1Button(_) => {
                let _ = writeln!(self.out, "Button: Target=\"{path}\"");
                if let Some(o) = object.object1() {
                    for name in BUTTON_PROPERTIES {
                        let v = o
                            .get(AvmString::new_utf8(activation.gc(), *name), activation)
                            .unwrap_or(Value::Undefined);
                        let _ = write!(self.out, "Variable {path}.{name} = [getter/setter] ");
                        self.value(v, 1, activation);
                        self.out.push('\n');
                    }
                }
            }
            DisplayObject::EditText(_) => {
                let _ = writeln!(self.out, "Edit Text: Target=\"{path}\"");
                if let Some(o) = object.object1() {
                    self.text_field(o, activation);
                }
            }
            _ => {}
        }
        if let Some(c) = object.as_container() {
            let children: Vec<_> = c.iter_render_list().collect();
            for child in children {
                self.display_object(child, &path, activation);
            }
        }
    }

    /// A text field's properties: `name = value` four to a line, a string on a line of
    /// its own.
    fn text_field<'gc>(&mut self, o: Object<'gc>, activation: &mut Activation<'_, 'gc>) {
        let mut on_line = 0;
        let last = TEXT_FIELD_PROPERTIES.len() - 1;
        for (i, name) in TEXT_FIELD_PROPERTIES.iter().enumerate() {
            let v = o
                .get(AvmString::new_utf8(activation.gc(), *name), activation)
                .unwrap_or(Value::Undefined);
            let string = matches!(v, Value::String(_));
            if on_line > 0 && (string || on_line == 4) {
                self.out.push('\n');
                on_line = 0;
            }
            if on_line == 0 {
                self.out.push_str("    ");
            } else {
                self.out.push(' ');
            }
            let _ = write!(self.out, "{name} = ");
            self.value(v, 2, activation);
            if i < last {
                self.out.push(',');
            }
            on_line += 1;
            if string {
                self.out.push('\n');
                on_line = 0;
            }
        }
        if on_line > 0 {
            self.out.push('\n');
        }
    }

    /// A value; `depth` is the nesting of an object's members (their indent is two
    /// spaces per level, its closing bracket's one level less).
    fn value<'gc>(
        &mut self,
        value: Value<'gc>,
        depth: usize,
        activation: &mut Activation<'_, 'gc>,
    ) {
        match value {
            Value::Undefined => self.out.push_str("undefined"),
            Value::Null => self.out.push_str("null"),
            Value::Bool(b) => self.out.push_str(if b { "true" } else { "false" }),
            Value::Number(_) => {
                let s = value
                    .coerce_to_string(activation)
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                self.out.push_str(&s);
            }
            Value::String(s) => {
                let _ = write!(self.out, "\"{}\"", escape(&s.to_string()));
            }
            Value::MovieClip(_) => {
                let target = value
                    .coerce_to_string(activation)
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                let _ = write!(self.out, "[movieclip:{target}]");
            }
            Value::Object(o) => self.object(o, depth, activation),
        }
    }

    fn object<'gc>(&mut self, o: Object<'gc>, depth: usize, activation: &mut Activation<'_, 'gc>) {
        if let Some(f) = o.as_function() {
            match f.declared_name() {
                Some(name) => {
                    let _ = write!(self.out, "[function '{name}']");
                }
                None => self.out.push_str("[function]"),
            }
            return;
        }
        if let Some(d) = o.as_display_object() {
            let _ = write!(self.out, "[movieclip:{}]", d.path());
            return;
        }
        let array = o.is_native_array();
        // As the authoring tool prints it: the `[object #N` that should start it is missing.
        let _ = write!(
            self.out,
            ", class '{}']",
            if array { "Array" } else { "Object" }
        );
        let ptr = o.as_ptr();
        if self.seen.contains(&ptr) {
            return;
        }
        self.seen.push(ptr);
        let (open, close) = if array { ('[', ']') } else { ('{', '}') };
        let keys = keys_in_creation_order(o, activation);
        if keys.is_empty() {
            let _ = write!(self.out, " {open}{close}");
            return;
        }
        let _ = write!(self.out, " {open}");
        let indent = "  ".repeat(depth + 1);
        for (i, key) in keys.iter().enumerate() {
            let _ = write!(self.out, "{}\n{indent}{key}:", if i > 0 { "," } else { "" });
            let v = o.get(*key, activation).unwrap_or(Value::Undefined);
            self.value(v, depth + 1, activation);
        }
        let _ = write!(self.out, "\n{}{close}", "  ".repeat(depth));
    }
}

/// Adds `o` (when it draws something itself) and its children to `out`; `parent` is the
/// parent's matrix to the viewport, `look` its colour, blend and filters.
fn drawn(o: DisplayObject<'_>, parent: Matrix, look: u64, out: &mut Vec<SplashCraftDrawn>) {
    if !o.visible() {
        return;
    }
    let matrix = parent * o.base().matrix();
    let mut h = DefaultHasher::new();
    look.hash(&mut h);
    let ct = o.base().color_transform();
    for f in [ct.r_multiply, ct.g_multiply, ct.b_multiply, ct.a_multiply] {
        f.get().hash(&mut h);
    }
    (ct.r_add, ct.g_add, ct.b_add, ct.a_add).hash(&mut h);
    std::mem::discriminant(&o.blend_mode()).hash(&mut h);
    o.filters().len().hash(&mut h);
    let look = h.finish();
    let own = o.self_bounds(BoundsMode::Engine);
    if own.is_valid() && own != Default::default() {
        let world = matrix * own;
        let mut h = DefaultHasher::new();
        look.hash(&mut h);
        for v in [matrix.a, matrix.b, matrix.c, matrix.d] {
            v.to_bits().hash(&mut h);
        }
        (matrix.tx.get(), matrix.ty.get()).hash(&mut h);
        // What it shows: a drawing's changes, a text field's text and scrolling, a bitmap's
        // pixels, a shape tween's ratio, a video's frame.
        if let Some(d) = o.as_drawing() {
            d.splashcraft_version().hash(&mut h);
        }
        if let Some(t) = o.as_edit_text() {
            t.text().hash(&mut h);
            t.scroll().hash(&mut h);
            t.hscroll().to_bits().hash(&mut h);
            t.selection().map(|s| (s.start(), s.end())).hash(&mut h);
        }
        if let Some(b) = o.as_bitmap() {
            (
                b.bitmap_data().splashcraft_version(),
                b.bitmap_data().width(),
            )
                .hash(&mut h);
        }
        if o.as_morph_shape().is_some() {
            o.ratio().hash(&mut h);
        }
        if let Some(v) = o.as_video() {
            match v.splashcraft_frame() {
                Some(f) => f.hash(&mut h),
                // A stream's frame isn't known here: taken as new every time.
                None => {
                    static STREAM: std::sync::atomic::AtomicU64 =
                        std::sync::atomic::AtomicU64::new(0);
                    STREAM
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                        .hash(&mut h)
                }
            }
        }
        out.push(SplashCraftDrawn {
            id: o.as_ptr() as usize,
            bounds: [
                world.x_min.to_pixels(),
                world.y_min.to_pixels(),
                world.x_max.to_pixels(),
                world.y_max.to_pixels(),
            ],
            look: h.finish(),
        });
    }
    if let Some(c) = o.as_container() {
        for child in c.iter_render_list() {
            drawn(child, matrix, look, out);
        }
    }
}
