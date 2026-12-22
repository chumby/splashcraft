//! An SVG file as a command on a document: what File ▸ Import and JSFL's `importFile` share.

use std::sync::Arc;

use ide_command::{Command, FramePath, VectorClip, filters::Value};
use ide_render::fonts::FontDb;

/// The import of SVG (or SVGZ) `bytes` from file `source`: its paths as drawing objects,
/// grouped on `frame`, or without one as a graphic symbol named after the file. Text is laid
/// out with `fonts`. `now`: Unix seconds. With the library name (empty on the stage) and what
/// was left out.
pub fn import(
    doc: &ide_model::Document,
    source: &str,
    bytes: &[u8],
    now: u64,
    frame: Option<&FramePath>,
    fonts: Option<Arc<FontDb>>,
) -> Result<(Command, String, Vec<String>), String> {
    // (Only the faces the text uses are read.)
    let font_source = fonts.map(|db| {
        move |name: &str, bold: bool, italic: bool| {
            // Any font: the sans device font in this style, else whatever there is.
            let face = if name.is_empty() {
                db.find("_sans", bold, italic).or_else(|| db.fallback())
            } else {
                db.find(name, bold, italic)
            }?;
            Some((face.data()?.to_vec(), face.index))
        }
    });
    let im = crate::convert_with_fonts(bytes, font_source.as_ref().map(|f| f as &crate::Fonts))?;
    if im.elements.is_empty() {
        return Err(match im.notes.first() {
            Some(n) => format!("nothing to import: {n}"),
            None => "nothing to import".into(),
        });
    }
    let value = |v| match v {
        crate::Prop::Num(n) => Value::Num(n),
        crate::Prop::Str(t) => Value::Str(t),
    };
    // Groups with a blend mode or filters: movie clips with them.
    let clips = (im.clips.into_iter())
        .map(|c| VectorClip {
            id: c.id,
            elements: c.elements,
            blend: c.blend.map(str::to_owned),
            alpha: c.alpha,
            filters: (c.filters.into_iter())
                .map(|f| {
                    let props = (f.props.into_iter())
                        .map(|(k, v)| (k.to_owned(), value(v)))
                        .collect();
                    (f.kind.to_owned(), props)
                })
                .collect(),
        })
        .collect();
    let (cmd, name, more) =
        ide_command::import_vector(doc, source, im.elements, &im.bitmaps, clips, now, frame)
            .map_err(|e| e.to_string())?;
    let mut notes = im.notes;
    notes.extend(more);
    Ok((cmd, name, notes))
}
