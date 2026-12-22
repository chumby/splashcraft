//! File ▸ Import ▸ Import Video, "Embed FLV in SWF and play in timeline", as legacy 5.5 does it
//! (kitten.flv imported into a 24 fps document with the wizard's defaults). The FLV's frames go
//! into a video data file at the document's frame rate (`ide_xfl::video::flv_frames`), its sound
//! decoded to 16-bit PCM (`flv_sound`); the item is `<DOMVideoItem>` with the import path,
//! `videoType` and the stream's settings; an instance goes on the keyframe, centred on the view
//! (legacy 5.5 centres it on the visible part of the stage: x 114.95 at 100%, 115.85 at 50% for a
//! 320 px video on a 550 px stage; the stage's centre without a view), and the keyframe is
//! lengthened to the video's frames, the frames after it pushed along.
//!
//! Symbol type Movie clip or Graphic: the item is named "kitten.flv Video" and goes into a new
//! symbol named after the file ("kitten.flv"): its Layer 1 one keyframe as long as the video, the
//! video at (0, 0). The symbol's instance goes where the video would have (a movie clip's with its
//! centre as `centerPoint3DX/Y`, a graphic's with `loop="loop"`), and the timeline is not
//! lengthened, Expand timeline or not (the wizard's Finish page says it will be).

use crate::{Command, Error, FramePath, ImportError, PageElement};
use ide_model::{Document, LibItem};

/// The wizard's Embedding choices (all on by default, as in legacy 5.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Embed {
    /// Place instance on stage.
    pub place: bool,
    /// Expand timeline if needed.
    pub expand: bool,
    /// Include audio.
    pub audio: bool,
    /// Symbol type: `None` for Embedded video, else Movie clip or Graphic.
    pub symbol: Option<crate::symbol::Kind>,
}

impl Default for Embed {
    fn default() -> Self {
        Self {
            place: true,
            expand: true,
            audio: true,
            symbol: None,
        }
    }
}

/// The FLV `bytes` (from `source`, a path) embedded as a video item, with an instance on
/// keyframe `frame` per `embed`, centred on `centre` (pixels; the stage's centre when `None`).
/// One step. Returns the command and the item's name.
pub fn import_flv(
    doc: &Document,
    source: &str,
    bytes: &[u8],
    now: u64,
    frame: &FramePath,
    embed: Embed,
    centre: Option<(f64, f64)>,
) -> Result<(Command, String), ImportError> {
    let Decoded {
        codec,
        fps,
        rate,
        bits,
        channels,
        width,
        height,
        length,
        frame_count,
        dat,
    } = decode(doc, bytes, embed.audio)?;

    let file = source
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(source)
        .to_owned();
    let mut media = doc
        .dom
        .media
        .clone()
        .unwrap_or_else(|| ide_model::List::new("media"));
    let name = match embed.symbol {
        Some(_) => crate::free_media_name(&media, &format!("{file} Video")),
        None => crate::free_media_name(&media, &file),
    };
    let href = crate::next_data_href(&media, now);
    let nz = |v: f64| (v != 0.0).then_some(v);
    media.push(LibItem {
        kind: "DOMVideoItem".into(),
        name: Some(name.clone()),
        item_id: Some(crate::symbol::item_id(doc, now)),
        source_external_filepath: Some(source.to_owned()),
        source_last_imported: Some(now),
        video_data_href: Some(href.clone()),
        video_type: ide_xfl::video::media_type(codec).map(str::to_owned),
        fps: nz(fps),
        rate: nz(rate),
        bits: (bits != 0).then_some(bits),
        width: Some(width),
        height: Some(height),
        length: nz(length),
        channels: (channels != 1).then_some(channels),
        ..Default::default()
    });
    let mut cmds = vec![Command::SetLibrary {
        media: Some(media),
        files: vec![(format!("bin/{href}"), Some(dat.into()))],
    }];
    let (w, h) = (f64::from(width), f64::from(height));
    let video = |matrix: Option<[f64; 6]>| {
        let mut inst = ide_model::VideoInstance {
            library_item_name: Some(name.clone()),
            frame_right: Some(w * 20.0),
            frame_bottom: Some(h * 20.0),
            ..Default::default()
        };
        if let Some(m) = matrix {
            crate::set_matrix(&mut inst.matrix, m);
        }
        PageElement::Video(inst)
    };
    // A symbol holding the video, named after the file.
    let symbol = match embed.symbol {
        Some(kind) => {
            let sym = if crate::library::symbol_item(doc, &file).is_some() {
                crate::symbol::next_name(doc)
            } else {
                file.clone()
            };
            // Its id after the video item's.
            let mut with_video = doc.clone();
            crate::apply(&mut with_video, &cmds[0]).map_err(|_| ImportError::Format)?;
            let id = crate::symbol::item_id(&with_video, now);
            let mut elements = ide_model::List::new("elements");
            elements.items.push(ide_model::Item::Typed(video(None)));
            let mut f = crate::symbol::symbol_file(&sym, kind, &id, now, elements);
            if let Some(fr) = f
                .item
                .timeline
                .as_mut()
                .and_then(|l| l.iter_mut().next())
                .and_then(|t| t.layers.as_mut()?.iter_mut().next())
                .and_then(|l| l.frames.as_mut()?.iter_mut().next())
            {
                fr.duration = (frame_count > 1).then_some(frame_count as u32);
            }
            cmds.push(crate::symbol::add_symbol(doc, &sym, kind, id, now, f));
            Some((sym, kind))
        }
        None => None,
    };
    // Expanding goes with placing (the wizard greys it out otherwise).
    if embed.place {
        let tl = doc.timeline(&frame.timeline).ok_or(Error::NoTimeline)?;
        let mut layers = tl.layers.clone().ok_or(Error::NoElement)?;
        let layer = layers.iter_mut().nth(frame.layer).ok_or(Error::NoElement)?;
        let f = layer
            .frames
            .as_mut()
            .and_then(|l| l.iter_mut().nth(frame.keyframe))
            .ok_or(Error::NoElement)?;
        let tw = |v: f64| (v * 20.0).round() / 20.0;
        let (cx, cy) = centre.unwrap_or((doc.dom.width() / 2.0, doc.dom.height() / 2.0));
        let (x, y) = (tw(cx - w / 2.0), tw(cy - h / 2.0));
        let placed = match &symbol {
            None => video(Some([1.0, 0.0, 0.0, 1.0, x, y])),
            Some((sym, kind)) => {
                let graphic = *kind == crate::symbol::Kind::Graphic;
                let mut inst = ide_model::element::SymbolInstance {
                    library_item_name: Some(sym.clone()),
                    symbol_type: kind.attr().map(str::to_owned),
                    loop_mode: graphic.then(|| "loop".to_owned()),
                    center_point_3d_x: (!graphic).then_some(x + w / 2.0),
                    center_point_3d_y: (!graphic).then_some(y + h / 2.0),
                    transformation_point: Some(ide_model::node::Wrapped::new(
                        "transformationPoint",
                        ide_model::geom::Point::default(),
                    )),
                    ..Default::default()
                };
                crate::set_matrix(&mut inst.matrix, [1.0, 0.0, 0.0, 1.0, x, y]);
                PageElement::SymbolInstance(inst)
            }
        };
        f.elements
            .get_or_insert_with(|| ide_model::List::new("elements"))
            .items
            .push(ide_model::Item::Typed(placed));
        // Expanding lengthens the keyframe's span, pushing the frames after it along.
        if embed.expand && symbol.is_none() {
            crate::frames::lengthen(layer, frame.keyframe, frame_count as u32);
        }
        cmds.push(Command::SetLayers {
            timeline: frame.timeline.clone(),
            layers: Some(layers),
        });
    }
    Ok((Command::Batch(cmds), name))
}

/// How many of the document's frames embedded video item `name` plays for (its length at
/// the document's frame rate); `None` for a video object or no such item.
pub fn frames_of(doc: &Document, name: &str) -> Option<u32> {
    let m = doc
        .dom
        .media
        .iter()
        .flat_map(|l| l.iter())
        .find(|m| m.kind == "DOMVideoItem" && m.name.as_deref() == Some(name))?;
    let length = m.length.filter(|l| *l > 0.0)?;
    Some((length * doc.dom.frame_rate()).round().max(1.0) as u32)
}

/// An FLV's stream as legacy 5.5 embeds it.
struct Decoded {
    codec: u8,
    fps: f64,
    rate: f64,
    bits: u32,
    channels: u32,
    width: u32,
    height: u32,
    length: f64,
    /// The number of frames at the document's rate.
    frame_count: usize,
    /// The video data file.
    dat: Vec<u8>,
}

/// The FLV `bytes` at the document's frame rate, with (`audio`) its sound as PCM.
fn decode(doc: &Document, bytes: &[u8], audio_on: bool) -> Result<Decoded, ImportError> {
    let tags = ide_xfl::video::flv_tags(bytes).ok_or(ImportError::VideoFormat)?;
    let fps = doc.dom.frame_rate();
    let (codec, frames) = ide_xfl::video::flv_frames(&tags, fps).ok_or(ImportError::VideoFormat)?;
    // Legacy 5.5 makes a black box of the others.
    if !matches!(codec, 2..=5) {
        return Err(ImportError::Decode(format!(
            "{} can't be embedded (Sorenson Spark, Screen Video and On2 VP6 can)",
            match codec {
                6 => "Screen Video 2".to_owned(),
                7 => "H.264 video".to_owned(),
                _ => format!("video codec {codec}"),
            }
        )));
    }
    let first = frames
        .iter()
        .find(|f| f.0 == 5)
        .ok_or_else(|| ImportError::Decode("the video has no keyframe".into()))?;
    let (width, height) = ide_render::video::frame_size(codec, &first.1)
        .ok_or_else(|| ImportError::Decode("the video's first frame doesn't decode".into()))?;
    // Sound that can't be read stops the import, as legacy 5.5's does (its message is in two lines
    // in the Output panel).
    let pcm = if audio_on {
        crate::flv_sound::decode(&tags).map_err(|format| {
            ImportError::Decode(format!(
                "The selected FLV file contains a supported video codec and an unsupported \
                 audio codec ({format}). Only video can be imported: turn Include audio off. \
                 Alternatively use the \"Load external video with playback component\" option."
            ))
        })?
    } else {
        None
    };
    let (rate, bits, channels, audio) = match &pcm {
        Some((rate, ch, samples)) => (
            f64::from(*rate),
            16,
            u32::from(*ch),
            Some(
                samples
                    .iter()
                    .flat_map(|s| s.to_le_bytes())
                    .collect::<Vec<u8>>(),
            ),
        ),
        None => (0.0, 0, 0, None),
    };
    let s = ide_xfl::video::Settings {
        codec,
        fps,
        rate,
        bits,
        channels,
        width,
        height,
        special: false,
    };
    let dat = ide_xfl::video::encode(&s, &frames, audio.as_deref());
    // Legacy 5.5 writes it with 15 significant digits ("20.7083333333333").
    let length = format!("{:.14e}", frames.len() as f64 / fps.max(1.0))
        .parse::<f64>()
        .unwrap_or(0.0);

    Ok(Decoded {
        codec,
        fps,
        rate,
        bits,
        channels,
        width,
        height,
        length,
        frame_count: frames.len(),
        dat,
    })
}

/// Video Properties ▸ Import… (another FLV) or Update (its source again) on embedded video
/// `name`: the item takes the FLV's stream and settings, `source` and the import time; its
/// name, item ID and data file name stay, and its instances take the new size. One step.
pub fn reembed(
    doc: &Document,
    name: &str,
    source: &str,
    bytes: &[u8],
    now: u64,
) -> Result<Command, ImportError> {
    let d = decode(doc, bytes, true)?;
    let mut new = doc.clone();
    let mut media = new.dom.media.clone().ok_or(Error::NoSymbol)?;
    let href = crate::next_data_href(&media, now);
    let m = media
        .iter_mut()
        .find(|m| m.kind == "DOMVideoItem" && m.name.as_deref() == Some(name))
        .ok_or(Error::NoSymbol)?;
    let href = m.video_data_href.clone().unwrap_or(href);
    let nz = |v: f64| (v != 0.0).then_some(v);
    m.source_external_filepath = Some(source.to_owned());
    m.source_last_imported = Some(now);
    m.video_data_href = Some(href.clone());
    m.video_type = ide_xfl::video::media_type(d.codec).map(str::to_owned);
    m.fps = nz(d.fps);
    m.rate = nz(d.rate);
    m.bits = (d.bits != 0).then_some(d.bits);
    m.width = Some(d.width);
    m.height = Some(d.height);
    m.length = nz(d.length);
    m.channels = (d.channels != 1).then_some(d.channels);
    m.is_special = None;
    new.dom.media = Some(media);
    crate::library::resize_video_instances(&mut new, name, f64::from(d.width), f64::from(d.height));
    // The instances' timelines, then the item with its new data.
    let mut cmds = Vec::new();
    let mut moved = new.clone();
    moved.dom.media = doc.dom.media.clone();
    cmds.push(crate::library::diff(doc, &moved));
    cmds.push(Command::SetLibrary {
        media: new.dom.media.clone(),
        files: vec![(format!("bin/{href}"), Some(d.dat.into()))],
    });
    Ok(Command::Batch(cmds))
}
