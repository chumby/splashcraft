//! File ▸ File Info…: the document's XMP metadata, as legacy 5.5's XMP panel shows it. The
//! Description tab's fields are edited (`ide_model::file_info`); Raw Data shows the packet. Legacy
//! 5.5's other tabs (IPTC, camera, video and audio data, Mobile SWF, DICOM…) are left out.

use crate::modal::{DialogButton as _, ShowModal as _};
use ide_model::file_info::{Copyright, Info};

/// The dialog while it is open.
pub struct FileInfo {
    /// The document's name, the dialog's title.
    pub title: String,
    pub info: Info,
    /// The packet as it was when the dialog opened (Raw Data, the dates).
    pub packet: Option<String>,
    /// When the document was made, for a document without a packet yet.
    pub created: Option<String>,
    raw: bool,
}

/// What the dialog's buttons did this frame.
pub enum Outcome {
    Open,
    Ok(Info),
    Cancel,
}

impl FileInfo {
    pub fn new(title: String, info: Info, packet: Option<String>, created: Option<String>) -> Self {
        Self {
            title,
            info,
            packet,
            created,
            raw: false,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome {
        let mut open = true;
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new(&self.title)
            .id(egui::Id::new("file info dialog"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(620.0)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show_modal(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.raw, false, "Description");
                    ui.selectable_value(&mut self.raw, true, "Raw Data");
                });
                ui.separator();
                if self.raw {
                    let mut text = self.packet.clone().unwrap_or_default();
                    egui::ScrollArea::both().max_height(420.0).show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut text)
                                .code_editor()
                                .interactive(false)
                                .desired_width(600.0),
                        );
                    });
                } else {
                    self.description(ui);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ok = ui
                            .add_sized([80.0, 22.0], egui::Button::new("OK"))
                            .ok_clicked();
                        cancel = ui
                            .add_sized([80.0, 22.0], egui::Button::new("Cancel"))
                            .cancel_clicked();
                    });
                });
            });
        if ok {
            Outcome::Ok(self.info.clone())
        } else if cancel || !open {
            Outcome::Cancel
        } else {
            Outcome::Open
        }
    }

    fn description(&mut self, ui: &mut egui::Ui) {
        let i = &mut self.info;
        let w = 470.0;
        egui::Grid::new("file info grid")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                let line = |ui: &mut egui::Ui, label: &str, s: &mut String| {
                    ui.label(label);
                    ui.add(egui::TextEdit::singleline(s).desired_width(w));
                    ui.end_row();
                };
                let area = |ui: &mut egui::Ui, label: &str, s: &mut String| {
                    ui.label(label);
                    ui.add(
                        egui::TextEdit::multiline(s)
                            .desired_width(w)
                            .desired_rows(3),
                    );
                    ui.end_row();
                };
                line(ui, "Document Title:", &mut i.title);
                line(ui, "Author:", &mut i.author);
                line(ui, "Author Title:", &mut i.author_title);
                area(ui, "Description:", &mut i.description);
                ui.label("Rating:");
                ui.horizontal(|ui| {
                    for n in 1..=5u8 {
                        let on = n <= i.rating;
                        let star = egui::RichText::new("★").size(16.0).color(if on {
                            egui::Color32::from_rgb(0xF0, 0x9A, 0x20)
                        } else {
                            egui::Color32::GRAY
                        });
                        if ui
                            .add(egui::Button::new(star).frame(false))
                            .on_hover_text(format!("{n} star{}", if n == 1 { "" } else { "s" }))
                            .clicked()
                        {
                            // Clicking the rating's own last star clears it.
                            i.rating = if i.rating == n { 0 } else { n };
                        }
                    }
                });
                ui.end_row();
                line(ui, "Description Writer:", &mut i.writer);
                area(ui, "Keywords:", &mut i.keywords);
                ui.label("");
                ui.label("ⓘ Semicolons or commas can be used to separate multiple values");
                ui.end_row();
                ui.label("Copyright Status:");
                egui::ComboBox::from_id_salt("file info copyright")
                    .selected_text(status(i.copyright))
                    .show_ui(ui, |ui| {
                        for c in [
                            Copyright::Unknown,
                            Copyright::Copyrighted,
                            Copyright::PublicDomain,
                        ] {
                            ui.selectable_value(&mut i.copyright, c, status(c));
                        }
                    });
                ui.end_row();
                area(ui, "Copyright Notice:", &mut i.notice);
                ui.label("Copyright Info URL:");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut i.url).desired_width(w - 90.0));
                    let url = i.url.trim();
                    if ui
                        .add_enabled(!url.is_empty(), egui::Button::new("Go To URL…"))
                        .clicked()
                    {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                    }
                });
                ui.end_row();
            });
        ui.separator();
        let p = self.packet.as_deref().unwrap_or("");
        let field = |n: &str| ide_model::xmp::field(p, n).map(str::to_owned);
        let created = field("xmp:CreateDate").or_else(|| self.created.clone());
        let modified = field("xmp:ModifyDate");
        let app = field("xmp:CreatorTool").unwrap_or_else(|| ide_model::xmp::TOOL.into());
        let format = field("dc:format").unwrap_or_else(|| "application/vnd.adobe.fla".into());
        egui::Grid::new("file info dates")
            .num_columns(4)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                ui.label("Created:");
                ui.label(created.as_deref().map(shown_date).unwrap_or_default());
                ui.label("Application:");
                ui.label(app);
                ui.end_row();
                ui.label("Modified:");
                ui.label(modified.as_deref().map(shown_date).unwrap_or_default());
                ui.label("Format:");
                ui.label(format);
                ui.end_row();
            });
    }
}

fn status(c: Copyright) -> &'static str {
    match c {
        Copyright::Unknown => "Unknown",
        Copyright::Copyrighted => "Copyrighted",
        Copyright::PublicDomain => "Public Domain",
    }
}

/// An XMP date (`2026-11-28T09:49:16-08:00`) as the panel shows it (`11/28/2026 - 9:49 AM`);
/// anything else as it is.
pub fn shown_date(d: &str) -> String {
    let parse = || -> Option<String> {
        let (date, time) = d.split_once('T')?;
        let mut ymd = date.split('-');
        let (y, m, day) = (ymd.next()?, ymd.next()?, ymd.next()?);
        let mut hm = time.split(':');
        let h: u32 = hm.next()?.parse().ok()?;
        let min: String = hm.next()?.chars().take(2).collect();
        let (h12, ap) = match h {
            0 => (12, "AM"),
            1..=11 => (h, "AM"),
            12 => (12, "PM"),
            _ => (h - 12, "PM"),
        };
        Some(format!(
            "{}/{}/{y} - {h12}:{min} {ap}",
            m.parse::<u32>().ok()?,
            day.parse::<u32>().ok()?
        ))
    };
    parse().unwrap_or_else(|| d.to_owned())
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates_as_panel() {
        assert_eq!(
            super::shown_date("2026-11-28T09:49:16-08:00"),
            "11/28/2026 - 9:49 AM"
        );
        assert_eq!(
            super::shown_date("2026-01-02T00:05:00Z"),
            "1/2/2026 - 12:05 AM"
        );
        assert_eq!(super::shown_date("2026-01-02T13:05"), "1/2/2026 - 1:05 PM");
    }
}
