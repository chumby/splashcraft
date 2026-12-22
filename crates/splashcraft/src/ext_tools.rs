//! Extensible tools (JSFL, PLAN §12a J3): the `.jsfl` scripts in the Tools folder, each in
//! an engine of its own that lives while SplashCraft runs. The stage feeds the active one
//! the pointer and keys and draws its drawing-layer preview; what it makes (with
//! `path.makeShape()` and the like) becomes History steps, one per call, as commands' do.

use std::path::{Path, PathBuf};

use ide_jsfl::tool::{Draw, OptionValue, ToolConfig, ToolOption};
use serde_json::Value;

use crate::session::Session;

/// One extensible tool.
pub struct ExtTool {
    pub file: PathBuf,
    pub engine: ide_jsfl::Engine,
    pub config: ToolConfig,
    pub options: Vec<(ToolOption, OptionValue)>,
    /// The document state the engine has (its name and the session's revision).
    synced: Option<(String, u64)>,
    /// The last error a callback threw.
    pub error: Option<String>,
    /// `setIcon`'s picture (a PNG beside the script; legacy 5.5's are 16 × 15).
    pub icon: Option<egui::ColorImage>,
    texture: Option<egui::TextureHandle>,
}

impl std::fmt::Debug for ExtTool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExtTool")
            .field("file", &self.file)
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

/// The SplashCraft Tools folder (beside Commands): extensible tools, as legacy 5.5's
/// `Configuration/Tools`.
#[cfg(not(target_arch = "wasm32"))]
pub fn tools_dir() -> Option<PathBuf> {
    crate::commands_dir()?.parent().map(|d| d.join("Tools"))
}

/// Loads every tool script in `dir` (by name), each configured (`configureTool`) with its
/// options' defaults (`notifySettingsChanged`). A script that fails is reported and left
/// out.
pub fn load(dir: &Path, fonts: Option<std::sync::Arc<ide_render::fonts::FontDb>>) -> Vec<ExtTool> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("jsfl"))
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let mut tools: Vec<ExtTool> = files
        .into_iter()
        .filter_map(|f| match load_one(&f, fonts.clone()) {
            Ok(t) => Some(t),
            Err(e) => {
                eprintln!("{}: {e}", f.display());
                None
            }
        })
        .collect();
    // toolObj.position: each tool's place among them.
    for (i, t) in tools.iter_mut().enumerate() {
        if let Some(s) = t.engine.tool() {
            s.config.position = i as i32;
        }
    }
    tools
}

#[cfg(not(target_arch = "wasm32"))]
fn host() -> Box<dyn ide_jsfl::Host> {
    Box::new(ide_jsfl::LocalFiles)
}

#[cfg(target_arch = "wasm32")]
fn host() -> Box<dyn ide_jsfl::Host> {
    ide_jsfl::default_host()
}

fn load_one(
    file: &Path,
    fonts: Option<std::sync::Arc<ide_render::fonts::FontDb>>,
) -> Result<ExtTool, String> {
    let script = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    let mut engine = ide_jsfl::Engine::new(host(), fonts, Vec::new(), Default::default());
    engine.eval(&script)?;
    engine.call("configureTool", &[])?;
    let config = engine.tool().map(|t| t.config.clone()).unwrap_or_default();
    let options = if config.options_file.is_empty() {
        Vec::new()
    } else {
        let path = file.with_file_name(&config.options_file);
        std::fs::read_to_string(path)
            .map(|x| ide_jsfl::tool::parse_options(&x))
            .unwrap_or_default()
    };
    for (o, v) in &options {
        engine.set_tool_option(&o.variable, v)?;
    }
    engine.call("notifySettingsChanged", &[])?;
    let _ = engine.take();
    let icon = (!config.icon.is_empty())
        .then(|| std::fs::read(file.with_file_name(&config.icon)).ok())
        .flatten()
        .and_then(|b| png_rgba(&b));
    Ok(ExtTool {
        file: file.to_path_buf(),
        engine,
        config,
        options,
        synced: None,
        error: None,
        icon,
        texture: None,
    })
}

/// A PNG as an RGBA picture.
fn png_rgba(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let px = &buf[..info.buffer_size()];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => px.to_vec(),
        png::ColorType::Rgb => px
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => px
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => px.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [info.width as usize, info.height as usize],
        &rgba,
    ))
}

impl ExtTool {
    /// The name the Tools panel shows (its menu string, else its tooltip or name).
    pub fn title(&self) -> String {
        [&self.config.menu, &self.config.tooltip, &self.config.name]
            .into_iter()
            .find(|s| !s.is_empty())
            .cloned()
            .unwrap_or_else(|| {
                self.file
                    .file_stem()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            })
    }

    /// The icon as a texture, made the first time it is shown.
    pub fn texture(&mut self, ctx: &egui::Context) -> Option<&egui::TextureHandle> {
        if self.texture.is_none() {
            let img = self.icon.clone()?;
            let name = format!("ext-tool-{}", self.file.display());
            self.texture = Some(ctx.load_texture(name, img, egui::TextureOptions::NEAREST));
        }
        self.texture.as_ref()
    }

    /// The Tools panel's two-letter label.
    pub fn label(&self) -> String {
        self.title()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .take(2)
            .collect()
    }

    /// Changes option `i` and tells the tool (`notifySettingsChanged`).
    pub fn set_option(&mut self, i: usize, v: OptionValue) {
        let Some((o, value)) = self.options.get_mut(i) else {
            return;
        };
        *value = v.clone();
        let var = o.variable.clone();
        let r = self
            .engine
            .set_tool_option(&var, &v)
            .and_then(|()| self.engine.call("notifySettingsChanged", &[]).map(|_| ()));
        self.error = r.err();
    }

    /// Calls the tool's `name(args…)` on the session's document (brought up to date
    /// first), and turns what it changed into History steps. Returns whether it changed
    /// the document.
    pub fn call(&mut self, s: &mut Session, name: &str, args: &[Value]) -> bool {
        let now = (s.name.clone(), s.revision);
        if self.synced.as_ref() != Some(&now) {
            self.engine
                .set_documents(vec![(s.name.clone(), (*s.doc).clone())]);
            self.synced = Some(now);
        }
        self.engine.set_toolbar(s.jsfl_toolbar());
        let layer = s.selected_layer.unwrap_or(0);
        self.engine
            .set_position(0, s.current().timeline.clone(), layer, s.current().frame);
        if let Some(t) = self.engine.tool() {
            t.view_matrix = s.place();
            t.snap_reach = s.snap_reach();
        }
        if let Err(e) = self.engine.call(name, args) {
            eprintln!("{}: {name}: {e}", self.title());
            self.error = Some(e);
        }
        // What the callback set (the Property inspector's controls, from any callback).
        if let Some(t) = self.engine.tool() {
            self.config = t.config.clone();
        }
        let out = self.engine.take();
        if !out.output.is_empty() {
            print!("{}", out.output);
        }
        if out.steps.is_empty() {
            return false;
        }
        match s.apply_jsfl(out) {
            Ok(_) => {
                self.synced = Some((s.name.clone(), s.revision));
                true
            }
            Err(e) => {
                self.error = Some(e);
                self.synced = None;
                false
            }
        }
    }

    /// The drawing layer's preview now (stage pixels).
    pub fn preview(&mut self) -> Vec<Draw> {
        self.engine
            .tool()
            .map(|t| t.preview.clone())
            .unwrap_or_default()
    }
}

/// Draws a tool's preview with `to_screen` (stage pixels to screen points).
pub fn draw_preview(
    painter: &egui::Painter,
    preview: &[Draw],
    to_screen: &dyn Fn(f64, f64) -> egui::Pos2,
) {
    let mut color = egui::Color32::BLACK;
    let mut at: Option<(f64, f64)> = None;
    let line = |a: (f64, f64), b: (f64, f64), c: egui::Color32| {
        painter.line_segment([to_screen(a.0, a.1), to_screen(b.0, b.1)], (1.0, c));
    };
    for d in preview {
        match *d {
            Draw::Color(c) => {
                color = egui::Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8);
            }
            Draw::MoveTo(x, y) => at = Some((x, y)),
            Draw::LineTo(x, y) => {
                if let Some(a) = at {
                    line(a, (x, y), color);
                }
                at = Some((x, y));
            }
            Draw::CurveTo(cx, cy, x, y) => {
                if let Some(a) = at {
                    let mut p = a;
                    for i in 1..=12 {
                        let t = f64::from(i) / 12.0;
                        let u = 1.0 - t;
                        let q = (
                            u * u * a.0 + 2.0 * u * t * cx + t * t * x,
                            u * u * a.1 + 2.0 * u * t * cy + t * t * y,
                        );
                        line(p, q, color);
                        p = q;
                    }
                }
                at = Some((x, y));
            }
            Draw::CubicTo(c1x, c1y, c2x, c2y, x, y) => {
                if let Some(a) = at {
                    let mut p = a;
                    for i in 1..=16 {
                        let t = f64::from(i) / 16.0;
                        let u = 1.0 - t;
                        let q = (
                            u * u * u * a.0
                                + 3.0 * u * u * t * c1x
                                + 3.0 * u * t * t * c2x
                                + t * t * t * x,
                            u * u * u * a.1
                                + 3.0 * u * u * t * c1y
                                + 3.0 * u * t * t * c2y
                                + t * t * t * y,
                        );
                        line(p, q, color);
                        p = q;
                    }
                }
                at = Some((x, y));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `setPI` and the controls a script hides or greys, from any callback, for Properties.
    #[test]
    fn property_inspector_controls() {
        let dir = std::env::temp_dir().join(format!("splashcraft-pi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("Pi.jsfl"),
            r#"function configureTool() { var t = fl.tools.activeTool; t.setToolName("pi"); t.setPI("shape"); t.showPIControl("fill", false); }
            function activate() { fl.tools.activeTool.enablePIControl("stroke", false); fl.tools.activeTool.showPIControl("fill", true); }"#,
        )
        .unwrap();
        let mut tools = load(&dir, None);
        std::fs::remove_dir_all(&dir).unwrap();
        let t = &mut tools[0];
        assert_eq!(t.config.pi, "shape");
        assert_eq!(t.config.pi_hidden, ["fill"]);
        let mut s = Session::new("t".into(), ide_model::Document::new_blank("t"), None);
        t.call(&mut s, "activate", &[]);
        assert!(t.config.pi_hidden.is_empty());
        assert_eq!(t.config.pi_disabled, ["stroke"]);
    }
}
