//! File ▸ Publish's files (also JSFL's `document.publish()`): the SWF, the GIF, JPEG and PNG
//! images, and the HTML page with its extra files, each where Publish Settings put it
//! beside the FLA. Nothing is written here: the caller writes the files it gets.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ide_model::Document;

use crate::export::PngColors;
use crate::{Options, Published, Settings, html, images};

/// What Publish makes.
#[derive(Debug, Default)]
pub struct PublishFiles {
    /// Each file and its bytes, in the order legacy 5.5's Publish writes them (SWF, images, page).
    pub files: Vec<(PathBuf, Vec<u8>)>,
    /// The SWF's compilation (its messages for Compiler Errors), when SWF is ticked.
    pub swf: Option<Published>,
    /// What couldn't be made (the HTML template, say).
    pub problems: Vec<String>,
    /// Legacy 5.5's warnings to show (Show warning message: an image tag with no image format
    /// ticked).
    pub warnings: Vec<String>,
}

/// Publishes `doc`, saved as `fla`. `png_colors` is the PNG's colour depth (legacy 5.5 takes Export
/// PNG's last one), `read_config` reads a file from the settings folder by relative path (the HTML
/// templates). `None` when Publish Settings tick no format.
pub fn publish_files(
    doc: &Arc<Document>,
    fla: &Path,
    opts: &Options,
    png_colors: PngColors,
    read_config: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Option<PublishFiles> {
    let settings = Settings::of(doc);
    let page = html::HtmlSettings::of(doc).path(fla);
    let swf = settings.swf_path(fla);
    let swc = settings.swc_path(fla);
    let mut image_settings = images::ImageSettings::of(doc);
    image_settings.gif_options = opts.gif_export;
    let image_paths = [
        image_settings.gif.path(fla, "gif"),
        image_settings.jpeg.path(fla, "jpg"),
        image_settings.png.path(fla, "png"),
    ];
    if swf.is_none() && swc.is_none() && page.is_none() && image_paths.iter().all(Option::is_none) {
        return None;
    }
    let fonts = opts.fonts.as_ref();
    let mut out = PublishFiles::default();
    if let Some(swf) = &swf {
        let p = crate::publish(doc.clone(), opts);
        out.files.push((swf.clone(), p.swf.clone()));
        if let Some(swd) = &p.swd {
            out.files.push((swf.with_extension("swd"), swd.clone()));
        }
        if let Some((text, _)) = &p.report {
            out.files
                .push((Published::report_path(swf), text.clone().into_bytes()));
        }
        // The RSLs its relative RSL URLs name, next to it.
        let dir = swf.parent().map(Path::to_path_buf).unwrap_or_default();
        for (name, data) in &p.files {
            out.files.push((dir.join(name), data.clone()));
        }
        for (path, data) in p.missing_skins(&dir) {
            out.files.push((path, data.to_vec()));
        }
        out.swf = Some(p);
    }
    // The SWC: the published movie (compiled for it even with the SWF format off) and its
    // catalog.
    if let Some(swc) = &swc {
        if out.swf.is_none() {
            out.swf = Some(crate::publish(doc.clone(), opts));
        }
        if let Some(p) = &out.swf
            && !p.messages.iter().any(|m| m.error)
        {
            out.files
                .push((swc.clone(), crate::swc_export::publish_swc(p, now_ms())));
        }
    }
    for (k, path) in image_paths.iter().enumerate() {
        let Some(path) = path else { continue };
        let bytes = match k {
            0 => images::gif(doc, fonts, &image_settings),
            1 => images::jpeg(doc, fonts, &image_settings),
            _ => images::png(doc, fonts, &image_settings, png_colors),
        };
        out.files.push((path.clone(), bytes));
    }
    if let Some(page_path) = &page {
        match page_files(doc, fla, page_path, fonts, read_config) {
            Ok((files, warn)) => {
                out.files.extend(files);
                if warn {
                    out.warnings.push(html::TAG_WARNING.to_owned());
                }
            }
            Err(e) => out.problems.push(e),
        }
    }
    Some(out)
}

/// `path` as the page links it: its name when beside the page, else relative to it.
fn from_page(path: &Path, dir: &Path) -> String {
    match path.parent() {
        Some(d) if d == dir => path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        _ => ide_command::source_path::relative(&path.to_string_lossy(), &dir.to_string_lossy())
            .trim_start_matches("./")
            .to_owned(),
    }
}

/// Files to write and their bytes.
type Files = Vec<(PathBuf, Vec<u8>)>;

/// The HTML page and its extra files (`swfobject.js` and the like), and whether to warn that the
/// template needs an image format that isn't ticked.
fn page_files(
    doc: &Arc<Document>,
    fla: &Path,
    page_path: &Path,
    fonts: Option<&Arc<ide_render::fonts::FontDb>>,
    read_config: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<(Files, bool), String> {
    let settings = Settings::of(doc);
    let h = html::HtmlSettings::of(doc);
    let dir = page_path.parent().unwrap_or(Path::new(""));
    // The SWF's path from the page (the default name when the SWF format is off).
    let swf = settings
        .swf_path(fla)
        .unwrap_or_else(|| fla.with_extension("swf"));
    let swf_rel = from_page(&swf, dir);
    // The image map's image: the first image format ticked.
    let images = images::ImageSettings::of(doc);
    let image = [
        images.gif.path(fla, "gif"),
        images.jpeg.path(fla, "jpg"),
        images.png.path(fla, "png"),
    ]
    .into_iter()
    .flatten()
    .next();
    let ticked = image.is_some();
    // None ticked: the GIF's name all the same.
    let image = image
        .or_else(|| {
            images::Format {
                enabled: true,
                ..images.gif.clone()
            }
            .path(fla, "gif")
        })
        .map(|p| from_page(&p, dir));
    let facts = html::movie_facts(doc, fonts.map(|f| &**f));
    let page = html::page(
        doc,
        &h,
        &html::PageInput {
            swf: &swf_rel,
            image: image.as_deref(),
            version: settings.version,
            facts: &facts,
            read: read_config,
        },
    )?;
    let warn = page.uses_image && !ticked && h.warn;
    let mut out = vec![(page_path.to_path_buf(), page.html)];
    for (name, bytes) in page.extra {
        out.push((dir.join(name), bytes));
    }
    Ok((out, warn))
}

/// Milliseconds since 1970.
fn now_ms() -> u64 {
    web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ide_command::publish_settings::{self as ps, HTML};

    /// Show warning message: an image tag with no image format ticked warns, and the page names the
    /// GIF; with the setting off, no warning.
    #[test]
    fn image_tag_warning() {
        let publish = |warn: &str| {
            let mut doc = Document::new_blank("w");
            let x = doc.publish_settings.as_mut().unwrap();
            ps::set(x, HTML, "TemplateFileName", "Image Map.html");
            ps::set(x, HTML, "showTagWarnMsg", warn);
            let read = |p: &str| {
                (p == "HTML/Image Map.html")
                    .then(|| b"$TTImage Map\n$DS\n$DF\n<img src=$IS usemap=$IU>\n".to_vec())
            };
            publish_files(
                &Arc::new(doc),
                Path::new("/d/w.fla"),
                &Options::default(),
                PngColors::Bits24Alpha,
                &read,
            )
            .unwrap()
        };
        let out = publish("1");
        assert_eq!(out.warnings, vec![html::TAG_WARNING.to_owned()]);
        let (_, page) = out
            .files
            .iter()
            .find(|(p, _)| p.extension().is_some_and(|e| e == "html"))
            .unwrap();
        assert!(String::from_utf8_lossy(page).contains("<img src=\"w.gif\""));
        assert!(publish("0").warnings.is_empty());
    }
}
