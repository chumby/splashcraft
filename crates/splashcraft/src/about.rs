//! Help ▸ About SplashCraft: the app's icon, version and licence, and the third-party
//! software it is built with (`credits.tsv`, written by `splashcraft-cli credits` from cargo metadata
//! and kept current by its test), each linked, with the licence notes that matter.

use crate::modal::{DialogButton as _, ShowModal as _};
/// Who holds SplashCraft's copyright.
pub const COPYRIGHT: &str = "Copyright © 2026 Blue Octy LLC";

/// SplashCraft's licence (the workspace's).
pub const LICENSE: &str = env!("CARGO_PKG_LICENSE");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The crates SplashCraft ships: name, version, licence, link.
const CREDITS: &str = include_str!("credits.tsv");

/// One third-party crate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Credit {
    pub name: &'static str,
    pub version: &'static str,
    pub license: &'static str,
    pub url: &'static str,
}

/// The crates of `credits.tsv`, by name.
pub fn credits() -> Vec<Credit> {
    CREDITS
        .lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some(Credit {
                name: f.next()?,
                version: f.next()?,
                license: f.next()?,
                url: f.next()?,
            })
        })
        .collect()
}

/// The notes above the list: where licences need more than the list says.
pub const NOTES: &[&str] = &[
    "SplashCraft is built with the open-source software below. Each crate is used under the \
     licence shown; where a crate offers a choice, SplashCraft takes MIT or Apache-2.0.",
    "Ruffle (ruffle-rs/ruffle, MIT OR Apache-2.0) provides the SWF reader and writer and the \
     Test Movie player, with its H.263 decoder (h263-rs) and the VP6 decoder from NihAV, \
     relicensed under MIT by its author for Ruffle.",
    "The built-in interface fonts come with egui (epaint_default_fonts): Hack (MIT, with the \
     Bitstream Vera licence), Ubuntu Light (Ubuntu Font Licence 1.0), and Noto Emoji and \
     emoji-icon-font (SIL Open Font Licence 1.1).",
    "Symphonia (audio decoding) and spellbook (spelling) are under the Mozilla Public Licence \
     2.0 and used unmodified; their source is at the links below.",
    "The ICU4X crates (icu_*, zerovec, yoke and others) are under the Unicode Licence v3.",
    "SplashCraft's ActionScript compilers (as2c, as3c) are part of SplashCraft, under its \
     licence.",
    "No Adobe software or files are included. Legacy configuration (ActionScript \
     classes, components, motion presets, code hints) is read from SplashCraft's settings \
     folder only when you copy it there yourself.",
];

/// The trademark notice under the licence line.
pub const TRADEMARKS: &str = "ActionScript is either a registered trademark or trademark of Adobe in \
     the United States and/or other countries.";

/// The About window's state: open, and the icon's texture once made.
#[derive(Default)]
pub struct About {
    pub open: bool,
    icon: Option<egui::TextureHandle>,
}

impl std::fmt::Debug for About {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("About")
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}

/// The app icon (`assets/icon.png`, 256 px) as RGBA.
fn icon_image() -> Option<egui::ColorImage> {
    let dec = png::Decoder::new(std::io::Cursor::new(
        &include_bytes!("../assets/icon.png")[..],
    ));
    let mut r = dec.read_info().ok()?;
    let mut buf = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).ok()?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [info.width as usize, info.height as usize],
        &buf[..info.buffer_size()],
    ))
}

impl About {
    pub fn show(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        if self.icon.is_none()
            && let Some(img) = icon_image()
        {
            self.icon = Some(ctx.load_texture("about icon", img, egui::TextureOptions::LINEAR));
        }
        let mut open = true;
        let mut close = false;
        egui::Window::new("About SplashCraft")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show_modal(ctx, |ui| {
                ui.set_width(560.0);
                ui.horizontal(|ui| {
                    if let Some(t) = &self.icon {
                        ui.add(egui::Image::new(t).fit_to_exact_size(egui::vec2(96.0, 96.0)));
                    }
                    ui.vertical(|ui| {
                        ui.add_space(8.0);
                        ui.heading("SplashCraft");
                        ui.label(format!("Version {VERSION}"));
                        ui.label("An authoring tool for SWF animations.");
                        ui.label(COPYRIGHT);
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Licence:");
                            ui.hyperlink_to("MIT", "https://opensource.org/license/mit");
                            ui.label("or");
                            ui.hyperlink_to(
                                "Apache-2.0",
                                "https://www.apache.org/licenses/LICENSE-2.0",
                            );
                            ui.label(format!("({LICENSE}), at your option."));
                        });
                        ui.add_space(4.0);
                        ui.small(TRADEMARKS);
                    });
                });
                ui.separator();
                ui.strong("Third-party software");
                let list = credits();
                egui::ScrollArea::vertical()
                    .max_height(320.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for n in NOTES {
                            ui.label(*n);
                            ui.add_space(4.0);
                        }
                        ui.add_space(4.0);
                        ui.label(format!("{} crates:", list.len()));
                        egui::Grid::new("about credits")
                            .num_columns(3)
                            .striped(true)
                            .show(ui, |ui| {
                                for c in &list {
                                    ui.hyperlink_to(c.name, c.url).on_hover_text(c.url);
                                    ui.label(c.version);
                                    ui.label(c.license);
                                    ui.end_row();
                                }
                            });
                    });
                ui.separator();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    close = ui.button("OK").only_clicked();
                });
            });
        if close || !open {
            self.open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credits_and_icon() {
        let c = credits();
        assert!(c.len() > 100, "{}", c.len());
        assert!(
            c.iter()
                .all(|c| !c.license.is_empty() && c.url.starts_with("http"))
        );
        assert!(c.iter().any(|c| c.name == "egui"));
        // Our own crates aren't third-party.
        assert!(
            !c.iter()
                .any(|c| c.name.starts_with("ide-") || c.name == "as2c")
        );
        let img = icon_image().expect("icon decodes");
        assert_eq!(img.size, [256, 256]);
        assert_eq!(LICENSE, "MIT OR Apache-2.0");
    }
}
