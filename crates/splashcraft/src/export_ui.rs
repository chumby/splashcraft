//! File ▸ Export ▸ Export Image… and Export Movie… (Export Selection is FXG only), as legacy 5.5
//! has them:
//!
//! - The save dialog's Format menu: Export Image offers SWF Movie, JPEG Image, GIF Image,
//!   PNG Image; Export Movie offers SWF Movie, Animated GIF, JPEG Sequence, GIF Sequence, PNG
//!   Sequence. Legacy 5.5's FXG and QuickTime (between them) are left out: not planned.
//! - Then the format's options: Export PNG (Width, Height, Resolution and Match Screen,
//!   Include, Colors, Filter, Interlaced, Smooth, Dither solid colors), Export JPEG (… Quality,
//!   Progressive display), Export GIF (… Colors, Transparent, Interlace, Smooth, Dither solid
//!   colors; Animated GIF adds Animation repetitions, 0 to repeat forever).
//! - The dialogs remember their settings for the session.
//!
//! What the files hold is `ide_publish::export`, with the options applied.

#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use crate::modal::{DialogButton as _, ShowModal as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ide_publish::export::{self, Area, Include, PngColors};
use ide_render::TimelineRef;

/// Export Image or Export Movie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Image,
    Movie,
}

/// A format of the save dialog's menu: its name and extension.
pub type Format = (&'static str, &'static str);

pub const IMAGE_FORMATS: &[Format] = &[
    ("SWF Movie", "swf"),
    ("JPEG Image", "jpg"),
    ("GIF Image", "gif"),
    ("PNG Image", "png"),
];

pub const MOVIE_FORMATS: &[Format] = &[
    ("SWF Movie", "swf"),
    ("Animated GIF", "gif"),
    ("JPEG Sequence", "jpg"),
    ("GIF Sequence", "gif"),
    ("PNG Sequence", "png"),
];

pub fn formats(kind: Kind) -> &'static [Format] {
    match kind {
        Kind::Image => IMAGE_FORMATS,
        Kind::Movie => MOVIE_FORMATS,
    }
}

/// The options dialogs' settings, kept between exports.
#[derive(Debug, Clone, PartialEq)]
pub struct Memory {
    pub dpi: f64,
    pub include: Include,
    pub png_colors: PngColors,
    pub filter: usize,
    pub interlaced: bool,
    pub smooth: bool,
    pub dither: bool,
    pub quality: u8,
    pub progressive: bool,
    pub gif_colors: usize,
    pub transparent: bool,
    /// Export GIF's Interlace (Export PNG's is `interlaced`).
    pub gif_interlace: bool,
    pub repetitions: u16,
}

/// [`Memory`] as the settings folder's `export.json` keeps it: legacy 5.5 keeps the Export dialogs'
/// settings between runs, and Publish follows Export PNG's colours and Export GIF's.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Saved {
    dpi: f64,
    /// "minimum" or "full".
    include: String,
    /// "8", "24" or "24alpha".
    png_colors: String,
    filter: usize,
    interlaced: bool,
    smooth: bool,
    dither: bool,
    quality: u8,
    progressive: bool,
    gif_colors: usize,
    transparent: bool,
    gif_interlace: bool,
    repetitions: u16,
}

impl Default for Saved {
    fn default() -> Self {
        Saved::of(&Memory::default())
    }
}

impl Saved {
    fn of(m: &Memory) -> Saved {
        Saved {
            dpi: m.dpi,
            include: match m.include {
                Include::MinimumImageArea => "minimum",
                Include::FullDocumentSize => "full",
            }
            .into(),
            png_colors: match m.png_colors {
                PngColors::Bits8 => "8",
                PngColors::Bits24 => "24",
                PngColors::Bits24Alpha => "24alpha",
            }
            .into(),
            filter: m.filter,
            interlaced: m.interlaced,
            smooth: m.smooth,
            dither: m.dither,
            quality: m.quality,
            progressive: m.progressive,
            gif_colors: m.gif_colors,
            transparent: m.transparent,
            gif_interlace: m.gif_interlace,
            repetitions: m.repetitions,
        }
    }

    fn memory(&self) -> Memory {
        Memory {
            dpi: self.dpi,
            include: if self.include == "full" {
                Include::FullDocumentSize
            } else {
                Include::MinimumImageArea
            },
            png_colors: match self.png_colors.as_str() {
                "8" => PngColors::Bits8,
                "24" => PngColors::Bits24,
                _ => PngColors::Bits24Alpha,
            },
            filter: self.filter,
            interlaced: self.interlaced,
            smooth: self.smooth,
            dither: self.dither,
            quality: self.quality.min(100),
            progressive: self.progressive,
            gif_colors: self.gif_colors.min(7),
            transparent: self.transparent,
            gif_interlace: self.gif_interlace,
            repetitions: self.repetitions,
        }
    }
}

fn memory_file() -> Option<PathBuf> {
    crate::spelling::config_dir().map(|d| d.join("export.json"))
}

impl Memory {
    /// The settings last used, from the settings folder (the defaults without one).
    pub fn load() -> Memory {
        memory_file()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| Memory::from_json(&t))
            .unwrap_or_default()
    }

    fn from_json(t: &str) -> Option<Memory> {
        serde_json::from_str::<Saved>(t).ok().map(|s| s.memory())
    }

    fn to_json(&self) -> String {
        serde_json::to_string_pretty(&Saved::of(self)).unwrap_or_default()
    }

    /// Keeps the settings in the settings folder for the next run.
    pub fn save(&self) {
        if let Some(p) = memory_file() {
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = crate::write_file(p, self.to_json());
        }
    }

    /// Export GIF's Colors, Transparent and Interlace.
    pub fn gif_options(&self) -> ide_publish::images::GifOptions {
        ide_publish::images::GifOptions {
            colors: ide_publish::images::GifOptions::colors_of(self.gif_colors),
            transparent: self.transparent,
            interlace: self.gif_interlace,
        }
    }
}

impl Default for Memory {
    fn default() -> Self {
        Memory {
            dpi: 72.0,
            include: Include::MinimumImageArea,
            png_colors: PngColors::Bits24Alpha,
            filter: 0,
            interlaced: false,
            smooth: true,
            dither: false,
            quality: 80,
            progressive: false,
            gif_colors: 7,
            transparent: false,
            gif_interlace: false,
            repetitions: 0,
        }
    }
}

/// An export waiting on its options dialog.
#[derive(Debug, Clone)]
pub struct Pending {
    pub kind: Kind,
    pub format: Format,
    pub path: PathBuf,
    pub timeline: TimelineRef,
    pub frame: u32,
    /// A movie's frames: every scene's, in order.
    pub frames: Vec<(TimelineRef, u32)>,
    /// Include's two areas (stage pixels).
    pub min_rect: [f64; 4],
    pub full_rect: [f64; 4],
    pub width: u32,
    pub height: u32,
    pub m: Memory,
}

impl Pending {
    fn rect(&self) -> [f64; 4] {
        match self.m.include {
            Include::MinimumImageArea => self.min_rect,
            Include::FullDocumentSize => self.full_rect,
        }
    }

    /// Width × height for the area at the resolution.
    fn natural(&self) -> (u32, u32) {
        let r = self.rect();
        let k = self.m.dpi / 72.0;
        (
            ((r[2] - r[0]) * k).round().max(1.0) as u32,
            ((r[3] - r[1]) * k).round().max(1.0) as u32,
        )
    }

    /// A typed width (`axis` 0) or height (1): the resolution that gives it and the other side at
    /// that resolution, as legacy 5.5 fills them in (180 × 130 at width 100 is 72 high at 40 dpi;
    /// at height 200, 277 wide at 110.76 dpi).
    fn fit(&mut self, pixels: u32, axis: usize) {
        let r = self.rect();
        let k = f64::from(pixels) / (r[2 + axis] - r[axis]);
        if !k.is_finite() || k <= 0.0 {
            return;
        }
        let other = 1 - axis;
        let size = ((r[2 + other] - r[other]) * k).round().max(1.0) as u32;
        (self.width, self.height) = if axis == 0 {
            (pixels, size)
        } else {
            (size, pixels)
        };
        // Cut, not rounded, to two decimals (110.769 is 110.76).
        self.m.dpi = (k * 7200.0 + 1e-6).floor() / 100.0;
    }

    fn title(&self) -> &'static str {
        match self.format.1 {
            "png" => "Export PNG",
            "jpg" => "Export JPEG",
            _ => "Export GIF",
        }
    }
}

/// Starts an export to `path`: SWF Movie is written at once; the image formats open their
/// options. Returns the status line when done or refused.
pub fn begin(
    doc: &Arc<ide_model::Document>,
    fonts: Option<&Arc<ide_render::fonts::FontDb>>,
    kind: Kind,
    format: Format,
    path: &Path,
    (timeline, frame): (TimelineRef, u32),
    memory: &Memory,
) -> Result<Pending, String> {
    let frames = match kind {
        Kind::Image => vec![(timeline.clone(), frame)],
        Kind::Movie => export::movie_frames(doc),
    };
    let (timeline, frame) = match kind {
        Kind::Image => (timeline, frame),
        Kind::Movie => (TimelineRef::Scene(0), 0),
    };
    let full_rect = export::include_rect(doc, fonts, &timeline, frame, Include::FullDocumentSize);
    let min_rect = match kind {
        Kind::Image => {
            export::include_rect(doc, fonts, &timeline, frame, Include::MinimumImageArea)
        }
        // A movie's content over all its frames.
        Kind::Movie => frames
            .iter()
            .map(|(t, f)| export::include_rect(doc, fonts, t, *f, Include::MinimumImageArea))
            .reduce(|a, b| {
                [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ]
            })
            .unwrap_or(full_rect),
    };
    let mut m = memory.clone();
    if kind == Kind::Movie {
        // Legacy 5.5 offers a movie's sequence at the stage's size.
        m.include = Include::FullDocumentSize;
    }
    let mut p = Pending {
        kind,
        format,
        path: path.to_path_buf(),
        timeline,
        frame,
        frames,
        min_rect,
        full_rect,
        width: 0,
        height: 0,
        m,
    };
    (p.width, p.height) = p.natural();
    Ok(p)
}

/// Writes the export: the files written.
pub fn write(
    doc: &Arc<ide_model::Document>,
    fonts: Option<&Arc<ide_render::fonts::FontDb>>,
    p: &Pending,
) -> Result<Vec<PathBuf>, String> {
    let area = |timeline: &TimelineRef, frame: u32| Area {
        timeline: timeline.clone(),
        frame,
        rect: p.rect(),
        width: p.width,
        height: p.height,
    };
    let one = |t: &TimelineRef, frame: u32| match p.format.1 {
        "png" => export::png(
            doc,
            fonts,
            &area(t, frame),
            &export::PngOptions {
                colors: p.m.png_colors,
                write: export::PngWrite {
                    filter: export::PngFilter::of_menu(p.m.filter),
                    interlaced: p.m.interlaced,
                },
                smooth: p.m.smooth,
            },
        ),
        "jpg" => export::jpeg(doc, fonts, &area(t, frame), p.m.quality, p.m.progressive),
        _ => export::gif(
            doc,
            fonts,
            &area(t, frame),
            export::Solids::of(p.m.dither, ide_publish::images::ImageSettings::of(doc).as3),
            &p.m.gif_options(),
            p.m.smooth,
        ),
    };
    let put = |path: &Path, bytes: Vec<u8>| {
        crate::write_file(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
    };
    let mut out = Vec::new();
    match (p.kind, p.format.0) {
        (Kind::Image, _) => {
            put(&p.path, one(&p.timeline, p.frame))?;
            out.push(p.path.clone());
        }
        (Kind::Movie, "Animated GIF") => {
            put(
                &p.path,
                export::animated_gif(
                    doc,
                    fonts,
                    &area(&p.timeline, 0),
                    &p.frames,
                    &export::AnimOptions {
                        gif: p.m.gif_options(),
                        solids: export::Solids::of(
                            p.m.dither,
                            ide_publish::images::ImageSettings::of(doc).as3,
                        ),
                        smooth: p.m.smooth,
                        repetitions: p.m.repetitions,
                    },
                ),
            )?;
            out.push(p.path.clone());
        }
        (Kind::Movie, _) => {
            let dir = p.path.parent().unwrap_or(Path::new(""));
            let name = p
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            for (k, (t, f)) in p.frames.iter().enumerate() {
                let path = dir.join(export::sequence_name(&name, k as u32));
                put(&path, one(t, *f))?;
                out.push(path);
            }
        }
    }
    Ok(out)
}

/// The width and height an image export takes (Export GIF's alert at OK, "between 4 and 8000"; the
/// resolution follows them, 5000 dpi was taken).
pub const SIZE_RANGE: crate::range_field::Range = crate::range_field::Range {
    min: 4.0,
    max: 8000.0,
    decimals: 0,
    unit: "",
};

/// The alert OK gives when the width or the height is out of [`SIZE_RANGE`].
pub fn size_alert(p: &Pending) -> Option<String> {
    size_alert_of(p.width, p.height)
}

fn size_alert_of(width: u32, height: u32) -> Option<String> {
    let ok = |v: u32| (SIZE_RANGE.min..=SIZE_RANGE.max).contains(&f64::from(v));
    (!(ok(width) && ok(height))).then(|| SIZE_RANGE.message())
}

/// What the options dialog decided.
pub enum Outcome {
    Ok,
    Cancel,
}

/// The format's options dialog.
pub fn dialog(ctx: &egui::Context, p: &mut Pending) -> Option<Outcome> {
    let mut done = None;
    let mut open = true;
    let animated = p.format.0 == "Animated GIF";
    egui::Window::new(p.title())
        .collapsible(false)
        .resizable(false)
        .open(&mut open)
        .show_modal(ctx, |ui| {
            ui.horizontal_top(|ui| {
                egui::Grid::new("export options")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label("Width:");
                        ui.horizontal(|ui| {
                            if ui
                                .add(egui::DragValue::new(&mut p.width).range(1..=99999))
                                .changed()
                            {
                                p.fit(p.width, 0);
                            }
                            ui.label("pixels");
                        });
                        ui.end_row();
                        ui.label("Height:");
                        ui.horizontal(|ui| {
                            if ui
                                .add(egui::DragValue::new(&mut p.height).range(1..=99999))
                                .changed()
                            {
                                p.fit(p.height, 1);
                            }
                            ui.label("pixels");
                        });
                        ui.end_row();
                        ui.label("Resolution:");
                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    egui::DragValue::new(&mut p.m.dpi)
                                        .range(1.0..=99999.0)
                                        .max_decimals(2),
                                )
                                .changed()
                            {
                                (p.width, p.height) = p.natural();
                            }
                            ui.label("dpi");
                            if ui.button("Match Screen").clicked() {
                                p.m.dpi = 72.0;
                                (p.width, p.height) = p.natural();
                            }
                        });
                        ui.end_row();
                        if !animated {
                            ui.label("Include:");
                            let before = p.m.include;
                            egui::ComboBox::from_id_salt("export include")
                                .selected_text(match p.m.include {
                                    Include::MinimumImageArea => "Minimum Image Area",
                                    Include::FullDocumentSize => "Full Document Size",
                                })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut p.m.include,
                                        Include::MinimumImageArea,
                                        "Minimum Image Area",
                                    );
                                    ui.selectable_value(
                                        &mut p.m.include,
                                        Include::FullDocumentSize,
                                        "Full Document Size",
                                    );
                                });
                            if p.m.include != before {
                                (p.width, p.height) = p.natural();
                            }
                            ui.end_row();
                        }
                        match p.format.1 {
                            "png" => {
                                ui.label("Colors:");
                                egui::ComboBox::from_id_salt("export png colors")
                                    .selected_text(match p.m.png_colors {
                                        PngColors::Bits8 => "8 bit",
                                        PngColors::Bits24 => "24 bit",
                                        PngColors::Bits24Alpha => "24 bit with alpha channel",
                                    })
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut p.m.png_colors,
                                            PngColors::Bits8,
                                            "8 bit",
                                        );
                                        ui.selectable_value(
                                            &mut p.m.png_colors,
                                            PngColors::Bits24,
                                            "24 bit",
                                        );
                                        ui.selectable_value(
                                            &mut p.m.png_colors,
                                            PngColors::Bits24Alpha,
                                            "24 bit with alpha channel",
                                        );
                                    });
                                ui.end_row();
                                ui.label("Filter:");
                                let names = ["None", "Sub", "Up", "Average", "Paeth", "Adaptive"];
                                egui::ComboBox::from_id_salt("export png filter")
                                    .selected_text(names[p.m.filter.min(5)])
                                    .show_ui(ui, |ui| {
                                        for (i, n) in names.iter().enumerate() {
                                            ui.selectable_value(&mut p.m.filter, i, *n);
                                        }
                                    });
                                ui.end_row();
                                ui.label("");
                                ui.vertical(|ui| {
                                    ui.checkbox(&mut p.m.interlaced, "Interlaced");
                                    ui.checkbox(&mut p.m.smooth, "Smooth");
                                    ui.checkbox(&mut p.m.dither, "Dither solid colors");
                                });
                                ui.end_row();
                            }
                            "jpg" => {
                                ui.label("Quality:");
                                ui.add(egui::DragValue::new(&mut p.m.quality).range(0..=100));
                                ui.end_row();
                                ui.label("Options:");
                                ui.checkbox(&mut p.m.progressive, "Progressive display");
                                ui.end_row();
                            }
                            _ => {
                                ui.label("Colors:");
                                let names = [
                                    "4 colors",
                                    "8 colors",
                                    "16 colors",
                                    "32 colors",
                                    "64 colors",
                                    "128 colors",
                                    "256 colors",
                                    "Standard colors",
                                ];
                                egui::ComboBox::from_id_salt("export gif colors")
                                    .selected_text(names[p.m.gif_colors.min(7)])
                                    .show_ui(ui, |ui| {
                                        for (i, n) in names.iter().enumerate() {
                                            ui.selectable_value(&mut p.m.gif_colors, i, *n);
                                        }
                                    });
                                ui.end_row();
                                ui.label("");
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.checkbox(&mut p.m.transparent, "Transparent");
                                        ui.checkbox(&mut p.m.smooth, "Smooth");
                                    });
                                    ui.vertical(|ui| {
                                        ui.checkbox(&mut p.m.gif_interlace, "Interlace");
                                        ui.checkbox(&mut p.m.dither, "Dither solid colors");
                                    });
                                });
                                ui.end_row();
                                if animated {
                                    ui.label("Animation:");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(&mut p.m.repetitions));
                                        ui.label("repetitions");
                                    });
                                    ui.end_row();
                                    ui.label("");
                                    ui.weak("(0 to repeat forever)");
                                    ui.end_row();
                                }
                            }
                        }
                    });
                ui.vertical(|ui| {
                    if ui
                        .add_sized([80.0, 22.0], egui::Button::new("OK"))
                        .ok_clicked()
                    {
                        done = Some(Outcome::Ok);
                    }
                    if ui
                        .add_sized([80.0, 22.0], egui::Button::new("Cancel"))
                        .cancel_clicked()
                    {
                        done = Some(Outcome::Cancel);
                    }
                });
            });
        });
    if !open {
        done = Some(Outcome::Cancel);
    }
    done
}

#[cfg(test)]
mod memory_tests {
    use super::*;

    /// Width and height from 4 to 8000 at OK, else legacy 5.5's alert.
    #[test]
    fn size_alert_as_legacy() {
        assert_eq!(size_alert_of(100, 60), None);
        assert_eq!(size_alert_of(4, 8000), None);
        let m = Some("Please enter a number between 4 and 8000.".to_owned());
        assert_eq!(size_alert_of(0, 4), m);
        assert_eq!(size_alert_of(99999, 8000), m);
    }

    /// The settings come back as kept; a file missing some (or from an older version) gives
    /// the defaults for those.
    #[test]
    fn memory_round_trip() {
        let m = Memory {
            include: Include::FullDocumentSize,
            png_colors: PngColors::Bits8,
            gif_colors: 2,
            transparent: true,
            gif_interlace: true,
            quality: 55,
            ..Memory::default()
        };
        assert_eq!(Memory::from_json(&m.to_json()), Some(m.clone()));
        let g = m.gif_options();
        assert_eq!(
            (g.colors, g.transparent, g.interlace),
            (Some(16), true, true)
        );
        let part = Memory::from_json(r#"{"gif_colors": 7, "png_colors": "24"}"#).unwrap();
        assert_eq!(
            part,
            Memory {
                png_colors: PngColors::Bits24,
                ..Memory::default()
            }
        );
        assert_eq!(Memory::default().gif_options(), Default::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Width, height and resolution follow each other.
    #[test]
    fn size_and_resolution_follow_as_legacy() {
        let mut p = Pending {
            kind: Kind::Image,
            format: ("PNG Image", "png"),
            path: PathBuf::new(),
            timeline: TimelineRef::Scene(0),
            frame: 0,
            frames: Vec::new(),
            min_rect: [10.0, 10.0, 190.0, 140.0],
            full_rect: [0.0, 0.0, 200.0, 150.0],
            width: 180,
            height: 130,
            m: Memory::default(),
        };
        p.m.include = Include::MinimumImageArea;
        p.fit(100, 0);
        assert_eq!((p.width, p.height, p.m.dpi), (100, 72, 40.0));
        p.fit(200, 1);
        assert_eq!((p.width, p.height, p.m.dpi), (277, 200, 110.76));
        p.m.dpi = 100.0;
        assert_eq!(p.natural(), (250, 181));
    }
}
