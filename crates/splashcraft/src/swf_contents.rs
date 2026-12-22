//! Window ▸ SWF Contents: a SWF movie's parts, grouped by kind (its frames, its scripts as
//! assembly, bitmaps, sounds, shapes, morph shapes, sprites, buttons, fonts, static text,
//! text fields, video, binary data), each with a preview below the list (a picture, a
//! sound to play, a text); Export Selected… and Export All… write them as files into a
//! folder chosen, in folders by kind (`ide_command::swf_extract`; `splashcraft-cli extract` writes
//! the same). Open SWF… picks the movie; the Files panel's Show SWF Contents does too.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ide_command::swf_extract::{Contents, Kind, Preview};

/// A row of the list: the main timeline's frames, the scripts, or a part (its index).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Row {
    Frames,
    Scripts,
    Item(usize),
}

/// What the panel asks the app for.
#[derive(Debug, Clone)]
pub enum Act {
    /// Open SWF…: a file to read.
    Open,
    /// Export…: a folder to write these rows' files into.
    Export(Vec<Row>),
}

/// A group of rows in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Group {
    Frames,
    Scripts,
    Kind(Kind),
}

/// What the preview shows.
enum Shown {
    Picture(egui::TextureHandle, [usize; 2]),
    Sound(u32, u16, Arc<Vec<i16>>),
    Text(String),
    Error(String),
}

#[derive(Default)]
pub struct SwfContents {
    path: Option<PathBuf>,
    bytes: Vec<u8>,
    contents: Option<Contents>,
    error: Option<String>,
    /// The scripts as assembly: the file's extension and text.
    scripts: Option<(&'static str, String)>,
    selected: BTreeSet<Row>,
    /// Where a shift-click's range starts.
    anchor: Option<Row>,
    closed: HashSet<Group>,
    /// What the preview was made for (the row, and the frame for Frames).
    shown_for: Option<(Row, u16)>,
    shown: Option<Shown>,
    player: Option<ide_player::preview::SoundPreview>,
    /// The frame the preview shows (from 1).
    frame: u16,
    /// A line under the buttons: the last export's result.
    note: String,
    acts: Vec<Act>,
}

impl std::fmt::Debug for SwfContents {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SwfContents")
            .field("path", &self.path)
            .field("selected", &self.selected)
            .finish_non_exhaustive()
    }
}

fn group_label(g: Group) -> &'static str {
    match g {
        Group::Frames => "Frames",
        Group::Scripts => "Scripts",
        Group::Kind(k) => k.label(),
    }
}

impl SwfContents {
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Reads the SWF at `path`; a status line.
    pub fn load(&mut self, path: &Path) -> String {
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        *self = SwfContents {
            path: Some(path.to_path_buf()),
            closed: std::mem::take(&mut self.closed),
            ..Default::default()
        };
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                self.error = Some(format!("{}: {e}", path.display()));
                return format!("{name}: {e}");
            }
        };
        match Contents::read(&bytes) {
            Ok(c) => {
                let opts = ide_asm::swf::Options {
                    swd: None,
                    sources: None,
                    abc: ide_asm::avm2::Options::default(),
                    name: Some(&name),
                    movie: None,
                };
                self.scripts = ide_asm::disassemble(&bytes, &opts)
                    .ok()
                    .filter(|d| {
                        d.text
                            .lines()
                            .any(|l| !l.trim().is_empty() && !l.trim_start().starts_with(';'))
                    })
                    .map(|d| (d.kind.extension(), d.text));
                self.frame = 1;
                let n = c.items.len();
                self.contents = Some(c);
                self.bytes = bytes;
                format!("{name}: {n} parts")
            }
            Err(e) => {
                self.error = Some(e.clone());
                format!("{name}: {e}")
            }
        }
    }

    /// Every row, in list order.
    fn rows(&self) -> Vec<(Group, Row)> {
        let mut out = Vec::new();
        let Some(c) = &self.contents else {
            return out;
        };
        out.push((Group::Frames, Row::Frames));
        if self.scripts.is_some() {
            out.push((Group::Scripts, Row::Scripts));
        }
        for (i, it) in c.items.iter().enumerate() {
            out.push((Group::Kind(it.kind), Row::Item(i)));
        }
        out
    }

    fn row_text(&self, r: Row) -> (String, String) {
        let Some(c) = &self.contents else {
            return Default::default();
        };
        match r {
            Row::Frames => (
                "Main timeline".into(),
                format!(
                    "{} frame{} as PNG, {} × {}",
                    c.frames,
                    if c.frames == 1 { "" } else { "s" },
                    c.width,
                    c.height
                ),
            ),
            Row::Scripts => (
                format!("Scripts.{}", self.scripts.as_ref().map_or("avm1", |s| s.0)),
                if c.as3 {
                    "ActionScript 3.0 as assembly".into()
                } else {
                    "ActionScript 1.0/2.0 as assembly".into()
                },
            ),
            Row::Item(i) => c
                .items
                .get(i)
                .map(|it| (it.title(), it.info.clone()))
                .unwrap_or_default(),
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) -> Vec<Act> {
        ui.horizontal(|ui| {
            if ui.button("Open SWF…").clicked() {
                self.acts.push(Act::Open);
            }
            let has = self.contents.is_some();
            if ui
                .add_enabled(
                    has && !self.selected.is_empty(),
                    egui::Button::new("Export Selected…"),
                )
                .clicked()
            {
                self.acts
                    .push(Act::Export(self.selected.iter().copied().collect()));
            }
            if ui
                .add_enabled(has, egui::Button::new("Export All…"))
                .on_hover_text("Every part, the scripts and every frame")
                .clicked()
            {
                let all = self.rows().into_iter().map(|r| r.1).collect();
                self.acts.push(Act::Export(all));
            }
        });
        if let Some(c) = &self.contents {
            let name = (self.path.as_deref())
                .and_then(Path::file_name)
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            ui.label(format!(
                "{name}: SWF {}, {} × {} px, {} fps, {} frame{}{}",
                c.version,
                c.width,
                c.height,
                c.frame_rate,
                c.frames,
                if c.frames == 1 { "" } else { "s" },
                if c.as3 { ", ActionScript 3.0" } else { "" }
            ));
        } else if let Some(e) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        } else {
            ui.weak(
                "Open a SWF movie to see its bitmaps, sounds, shapes, fonts, text, video \
                 and scripts, and to save them as files.",
            );
        }
        if !self.note.is_empty() {
            ui.weak(&self.note);
        }
        if self.contents.is_none() {
            return std::mem::take(&mut self.acts);
        }
        ui.separator();
        let list_h = (ui.available_height() * 0.5).max(120.0);
        egui::ScrollArea::vertical()
            .id_salt("swf contents list")
            .max_height(list_h)
            .auto_shrink([false, true])
            .show(ui, |ui| self.list(ui));
        ui.separator();
        self.preview(ui);
        std::mem::take(&mut self.acts)
    }

    fn list(&mut self, ui: &mut egui::Ui) {
        let mut cols = crate::table::Columns::load(ui.ctx(), "swf contents", &[190.0, 200.0]);
        let row_h = ui.spacing().interact_size.y;
        let w = ui.available_width().max(cols.total());
        let (head, _) = ui.allocate_exact_size(egui::vec2(w, row_h), egui::Sense::hover());
        cols.header(ui, head, head.left(), &["Name", "About"], None);
        let rows = self.rows();
        let visible: Vec<Row> = rows
            .iter()
            .filter(|(g, _)| !self.closed.contains(g))
            .map(|r| r.1)
            .collect();
        let text = ui.visuals().text_color();
        let mut last_group = None;
        let mut clicked: Option<(Row, egui::Modifiers)> = None;
        let mut export_one = None;
        for (g, row) in rows {
            if last_group != Some(g) {
                last_group = Some(g);
                let n = self.rows().iter().filter(|r| r.0 == g).count();
                let open = !self.closed.contains(&g);
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(w, row_h), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, ui.visuals().faint_bg_color);
                let label = format!("{} {} ({n})", if open { "▾" } else { "▸" }, group_label(g));
                ui.painter().text(
                    egui::pos2(rect.left() + 4.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    label,
                    egui::TextStyle::Body.resolve(ui.style()),
                    text,
                );
                if resp.clicked() {
                    if open {
                        self.closed.insert(g);
                    } else {
                        self.closed.remove(&g);
                    }
                }
            }
            if self.closed.contains(&g) {
                continue;
            }
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, row_h), egui::Sense::click());
            let sel = self.selected.contains(&row);
            if sel {
                ui.painter()
                    .rect_filled(rect, 0.0, ui.visuals().selection.bg_fill);
            } else if resp.hovered() {
                ui.painter()
                    .rect_filled(rect, 0.0, ui.visuals().widgets.hovered.weak_bg_fill);
            }
            let color = if sel {
                ui.visuals().selection.stroke.color
            } else {
                text
            };
            let (name, info) = self.row_text(row);
            let x0 = rect.left() + 12.0;
            crate::table::text_cell(
                ui,
                ui.painter(),
                cols.cell(rect, x0, 0, false),
                &name,
                color,
                egui::Id::new(("swf-cell", row, 0)),
            );
            crate::table::text_cell(
                ui,
                ui.painter(),
                cols.cell(rect, x0, 1, true),
                &info,
                color,
                egui::Id::new(("swf-cell", row, 1)),
            );
            if resp.clicked() {
                clicked = Some((row, ui.input(|i| i.modifiers)));
            }
            resp.context_menu(|ui| {
                if ui.button("Export…").clicked() {
                    export_one = Some(row);
                    ui.close();
                }
            });
        }
        if let Some((row, m)) = clicked {
            if m.shift
                && let Some(a) = self.anchor
            {
                let (i, j) = (
                    visible.iter().position(|r| *r == a).unwrap_or(0),
                    visible.iter().position(|r| *r == row).unwrap_or(0),
                );
                let (i, j) = (i.min(j), i.max(j));
                if !m.command {
                    self.selected.clear();
                }
                self.selected.extend(visible[i..=j].iter().copied());
            } else if m.command {
                if !self.selected.remove(&row) {
                    self.selected.insert(row);
                }
                self.anchor = Some(row);
            } else {
                self.selected = BTreeSet::from([row]);
                self.anchor = Some(row);
            }
        }
        if let Some(row) = export_one {
            // A row's menu exports the selection it is in, else the row.
            let rows = if self.selected.contains(&row) {
                self.selected.iter().copied().collect()
            } else {
                vec![row]
            };
            self.acts.push(Act::Export(rows));
        }
    }

    /// The preview of the row last clicked.
    fn preview(&mut self, ui: &mut egui::Ui) {
        let Some(row) = self.anchor.filter(|r| self.selected.contains(r)) else {
            ui.weak("Select a part to see it here.");
            return;
        };
        if row == Row::Frames {
            let total = self.contents.as_ref().map_or(1, |c| c.frames.max(1));
            ui.horizontal(|ui| {
                ui.label("Frame");
                ui.add(egui::Slider::new(&mut self.frame, 1..=total));
            });
        }
        let key = (row, if row == Row::Frames { self.frame } else { 0 });
        if self.shown_for != Some(key) {
            self.shown_for = Some(key);
            self.player = None;
            let width = ui.available_width().max(64.0);
            self.shown = Some(self.make(ui.ctx(), row, width));
        }
        match &self.shown {
            Some(Shown::Picture(tex, size)) => {
                let avail = ui.available_size() - egui::vec2(0.0, 4.0);
                let (w, h) = (size[0] as f32, size[1] as f32);
                let s = (avail.x / w).min(avail.y / h).clamp(0.01, 4.0);
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(w * s, h * s), egui::Sense::hover());
                checkerboard(ui.painter(), rect);
                ui.painter().image(
                    tex.id(),
                    rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }
            Some(Shown::Sound(rate, ch, pcm)) => {
                let secs = pcm.len() as f64 / f64::from(*rate) / f64::from((*ch).max(1));
                ui.label(format!(
                    "{rate} Hz, {}, {secs:.2} s",
                    if *ch == 2 { "stereo" } else { "mono" }
                ));
                let playing = self.player.is_some();
                if ui.button(if playing { "Stop" } else { "Play" }).clicked() {
                    if playing {
                        self.player = None;
                    } else {
                        match ide_player::preview::SoundPreview::play(*rate, *ch, pcm.clone()) {
                            Ok(p) => self.player = Some(p),
                            Err(e) => self.note = format!("Can't play the sound: {e}"),
                        }
                    }
                }
                wave(ui, *ch, pcm);
            }
            Some(Shown::Text(t)) => {
                egui::ScrollArea::both()
                    .id_salt("swf contents text")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(egui::RichText::new(t.as_str()).monospace())
                                .wrap_mode(egui::TextWrapMode::Extend),
                        );
                    });
            }
            Some(Shown::Error(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            None => {}
        }
    }

    /// Makes the preview of a row, `width` points wide at most for drawings.
    fn make(&self, ctx: &egui::Context, row: Row, width: f32) -> Shown {
        let Some(c) = &self.contents else {
            return Shown::Error("No movie.".into());
        };
        let picture = |name: &str, w: u32, h: u32, rgba: &[u8], pre: bool| {
            let size = [w as usize, h as usize];
            let img = if pre {
                egui::ColorImage::from_rgba_premultiplied(size, rgba)
            } else {
                egui::ColorImage::from_rgba_unmultiplied(size, rgba)
            };
            Shown::Picture(
                ctx.load_texture(name, img, egui::TextureOptions::LINEAR),
                size,
            )
        };
        let px = ((width * ctx.pixels_per_point()) as u32).clamp(64, 2048);
        match row {
            Row::Scripts => match &self.scripts {
                Some((_, t)) => {
                    let mut t: String = t.lines().take(2000).collect::<Vec<_>>().join("\n");
                    if self
                        .scripts
                        .as_ref()
                        .is_some_and(|s| s.1.lines().count() > 2000)
                    {
                        t.push_str("\n… (Export to see all of it)");
                    }
                    Shown::Text(t)
                }
                None => Shown::Text("No scripts.".into()),
            },
            Row::Frames => {
                #[cfg(not(target_family = "wasm"))]
                {
                    let scale = (f64::from(px) / c.width.max(c.height).max(1.0)).min(2.0);
                    let mut out = None;
                    let r = ide_player::offscreen::render_frames(
                        &self.bytes,
                        (c.width, c.height),
                        scale,
                        false,
                        &[self.frame],
                        &mut |_, p| {
                            out = Some(p);
                            Ok(())
                        },
                    );
                    match (r, out) {
                        (Ok(()), Some(p)) => picture("swf-frame", p.width, p.height, &p.rgba, true),
                        (Err(e), _) => Shown::Error(e),
                        _ => Shown::Error("No frame drawn.".into()),
                    }
                }
                #[cfg(target_family = "wasm")]
                {
                    let _ = (px, c);
                    Shown::Text("Frames are drawn in the desktop app.".into())
                }
            }
            Row::Item(i) => match c.preview(i) {
                Ok(Preview::Image(w, h, rgba)) => {
                    if w > 8192 || h > 8192 {
                        Shown::Text(format!("{w} × {h}: too large to show."))
                    } else {
                        picture("swf-image", w, h, &rgba, false)
                    }
                }
                Ok(Preview::Svg(svg)) => match ide_svg::draw_preview(svg.as_bytes(), px, 8.0) {
                    Ok((w, h, rgba)) => picture("swf-svg", w, h, &rgba, true),
                    Err(e) => Shown::Error(e),
                },
                Ok(Preview::Sound(r, ch, pcm)) => Shown::Sound(r, ch, Arc::new(pcm)),
                Ok(Preview::Text(t)) => Shown::Text(t),
                Err(e) => Shown::Error(e),
            },
        }
    }

    /// Writes `rows`' files into `dir`, in folders by kind; a status line.
    pub fn export(&mut self, dir: &Path, rows: &[Row]) -> String {
        let r = self.export_inner(dir, rows);
        self.note = match &r {
            Ok(s) | Err(s) => s.clone(),
        };
        self.note.clone()
    }

    fn export_inner(&self, dir: &Path, rows: &[Row]) -> Result<String, String> {
        let c = self.contents.as_ref().ok_or("No movie.")?;
        let mut written = 0usize;
        let mut write = |rel: &str, data: Vec<u8>| -> Result<(), String> {
            let p = dir.join(rel);
            if let Some(d) = p.parent() {
                std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
            }
            std::fs::write(&p, data).map_err(|e| format!("{}: {e}", p.display()))?;
            written += 1;
            Ok(())
        };
        let items: Vec<usize> = rows
            .iter()
            .filter_map(|r| match r {
                Row::Item(i) => Some(*i),
                _ => None,
            })
            .collect();
        let left_out = c.export(&items, &mut write)?;
        let stem = (self.path.as_deref())
            .and_then(Path::file_stem)
            .map_or_else(|| "movie".into(), |s| s.to_string_lossy().into_owned());
        if rows.contains(&Row::Scripts)
            && let Some((ext, text)) = &self.scripts
        {
            write(&format!("scripts/{stem}.{ext}"), text.clone().into_bytes())?;
        }
        #[cfg(not(target_family = "wasm"))]
        if rows.contains(&Row::Frames) {
            let all: Vec<u16> = (1..=c.frames.max(1)).collect();
            let digits = c.frames.max(1).to_string().len();
            ide_player::offscreen::render_frames(
                &self.bytes,
                (c.width, c.height),
                1.0,
                false,
                &all,
                &mut |n, p| {
                    let rgba = unpremultiply(p.rgba);
                    write(
                        &format!("frames/frame_{n:0digits$}.png"),
                        png(p.width, p.height, &rgba)?,
                    )
                },
            )?;
        }
        let mut s = format!("Wrote {written} files to {}.", dir.display());
        if !left_out.is_empty() {
            s.push_str(&format!(" Left out: {}.", left_out.join("; ")));
        }
        Ok(s)
    }
}

/// Frames of a SWF's main timeline drawn by the player, as PNG files (the hosts' JSFL
/// `fl.exportSWFContents`).
#[cfg(not(target_family = "wasm"))]
pub fn frame_pngs(
    swf: &[u8],
    stage: (f64, f64),
    scale: f64,
    transparent: bool,
    frames: &[u16],
) -> Result<Vec<(u16, Vec<u8>)>, String> {
    let mut out = Vec::new();
    ide_player::offscreen::render_frames(swf, stage, scale, transparent, frames, &mut |n, p| {
        out.push((n, png(p.width, p.height, &unpremultiply(p.rgba))?));
        Ok(())
    })?;
    Ok(out)
}

fn unpremultiply(mut rgba: Vec<u8>) -> Vec<u8> {
    for p in rgba.chunks_mut(4) {
        let a = u32::from(p[3]);
        if a != 0 && a != 255 {
            for c in &mut p[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    rgba
}

fn png(w: u32, h: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let mut wr = e.write_header().map_err(|e| e.to_string())?;
    wr.write_image_data(rgba).map_err(|e| e.to_string())?;
    drop(wr);
    Ok(out)
}

/// Grey and white squares behind a picture, so its transparent parts show.
fn checkerboard(p: &egui::Painter, r: egui::Rect) {
    p.rect_filled(r, 0.0, egui::Color32::WHITE);
    let s = 8.0;
    let clip = p.with_clip_rect(r.intersect(p.clip_rect()));
    let (nx, ny) = (
        (r.width() / s).ceil() as i32,
        (r.height() / s).ceil() as i32,
    );
    if nx * ny > 40000 {
        return;
    }
    for y in 0..ny {
        for x in (y % 2..nx).step_by(2) {
            let a = r.min + egui::vec2(x as f32 * s, y as f32 * s);
            clip.rect_filled(
                egui::Rect::from_min_size(a, egui::vec2(s, s)),
                0.0,
                egui::Color32::from_gray(230),
            );
        }
    }
}

/// A sound's peaks across the panel.
fn wave(ui: &mut egui::Ui, ch: u16, pcm: &[i16]) {
    let w = ui.available_width().max(32.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 60.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 2.0, ui.visuals().extreme_bg_color);
    let ch = usize::from(ch.max(1));
    let frames = pcm.len() / ch;
    if frames == 0 {
        return;
    }
    let cols = rect.width() as usize;
    let color = ui.visuals().text_color();
    for x in 0..cols {
        let (a, b) = (
            frames * x / cols,
            (frames * (x + 1) / cols).max(frames * x / cols + 1),
        );
        let peak = pcm[a * ch..(b * ch).min(pcm.len())]
            .iter()
            .map(|s| i32::from(*s).unsigned_abs())
            .max()
            .unwrap_or(0) as f32
            / 32768.0;
        let h = peak * rect.height() / 2.0;
        let cx = rect.left() + x as f32 + 0.5;
        p.line_segment(
            [
                egui::pos2(cx, rect.center().y - h),
                egui::pos2(cx, rect.center().y + h),
            ],
            egui::Stroke::new(1.0, color),
        );
    }
}
