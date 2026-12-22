//! Pictures of components for the stage, made by publishing them.

use crate::*;

/// Publishes `doc` as a SWF.
/// A movie of compiled clip instance `inst` (an AS2 v2 component) alone, for drawing it on the
/// authoring stage as legacy 5.5 does, by running it with its parameters. The instance keeps its
/// scale, skew and rotation; the movie's corner is at `origin` (pixels, in the instance's parent)
/// and the movie is `size` pixels.
#[derive(Clone, Debug)]
pub struct ComponentPreview {
    pub swf: Vec<u8>,
    pub origin: (f64, f64),
    pub size: (u32, u32),
}

/// Pixels around a preview's box (a component may draw a little outside its size).
pub(crate) const PREVIEW_MARGIN: f64 = 4.0;

/// The parameters of component `name`'s Component Definition, as an instance's are read.
pub(crate) fn definition_params(doc: &Document, name: &str) -> Vec<compiled_clip::Param> {
    ide_command::component::definition(doc, name)
        .map(|d| {
            d.params
                .into_iter()
                .map(|p| compiled_clip::Param {
                    name: if p.variable.is_empty() {
                        p.name
                    } else {
                        p.variable
                    },
                    kind: p.kind,
                    value: p.value,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The movie [`ComponentPreview`] describes, for `inst` (`None`: not a compiled clip's
/// instance, or it doesn't publish).
pub fn component_preview(
    doc: &Document,
    inst: &ide_model::element::SymbolInstance,
    opts: &Options,
) -> Option<ComponentPreview> {
    let name = inst.library_item_name.as_deref()?;
    // An ActionScript 3.0 UI component: published alone with the document's library (its classes
    // come from the ComponentShim, its skins are symbols).
    if inst.is_component() {
        return as3_component_preview(doc, inst, opts);
    }
    let item = doc
        .dom
        .media
        .iter()
        .flat_map(|l| l.iter())
        .find(|m| m.kind == "DOMCompiledClipItem" && m.name.as_deref() == Some(name))?
        .clone();
    let rect = |k: &str| {
        item.extra
            .attrs
            .iter()
            .find(|(a, _)| a == k)
            .and_then(|(_, v)| v.parse::<f64>().ok())
            .unwrap_or(0.0)
            / 20.0
    };
    let (l, t, r, b) = (
        rect("movieRectLeft"),
        rect("movieRectTop"),
        rect("movieRectRight"),
        rect("movieRectBottom"),
    );
    let m = inst
        .matrix
        .as_ref()
        .and_then(|w| w.get())
        .map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |m| m.values());
    let corners =
        [(l, t), (r, t), (r, b), (l, b)].map(|(x, y)| (m[0] * x + m[2] * y, m[1] * x + m[3] * y));
    let x0 = corners.iter().map(|c| c.0).fold(f64::MAX, f64::min) - PREVIEW_MARGIN;
    let y0 = corners.iter().map(|c| c.1).fold(f64::MAX, f64::min) - PREVIEW_MARGIN;
    let x1 = corners.iter().map(|c| c.0).fold(f64::MIN, f64::max) + PREVIEW_MARGIN;
    let y1 = corners.iter().map(|c| c.1).fold(f64::MIN, f64::max) + PREVIEW_MARGIN;
    let (x0, y0) = (x0.floor(), y0.floor());
    let size = (
        ((x1 - x0).ceil()).max(1.0) as u32,
        ((y1 - y0).ceil()).max(1.0) as u32,
    );
    // The document with only this instance and its item.
    let mut d = doc.clone();
    d.symbols.clear();
    d.dom.symbols = None;
    d.dom.folders = None;
    if let Some(media) = &mut d.dom.media {
        media.items.retain(|i| match i {
            ide_model::Item::Typed(x) => x.name.as_deref() == Some(name),
            _ => false,
        });
    }
    let mut placed = inst.clone();
    let mut pm = placed
        .matrix
        .as_ref()
        .and_then(|w| w.get())
        .cloned()
        .unwrap_or_default();
    pm.tx = Some(-x0);
    pm.ty = Some(-y0);
    placed.matrix = Some(ide_model::node::Wrapped::new("matrix", pm));
    placed.actionscript = None;
    let tls = d.dom.timelines.as_mut()?;
    tls.items.retain(|i| matches!(i, ide_model::Item::Typed(_)));
    tls.items.truncate(1);
    let tl = tls.iter_mut().next()?;
    let mut layer = tl.layers.as_ref()?.iter().next()?.clone();
    let mut frame = layer.frames.as_ref()?.iter().next()?.clone();
    let mut frames = ide_model::List::new("frames");
    // FLVPlayback runs in live preview, as legacy 5.5's stage shows it (a black box with a video
    // icon): `_global.isLivePreview` set on a first frame, the instance placed on the second, after
    // it. (The other v2 components are drawn as they run: in live preview the List loses its scroll
    // bar, which legacy 5.5 draws.)
    let live = item
        .extra
        .attrs
        .iter()
        .any(|(k, v)| k == "actionscriptClass" && v == "mx.video.FLVPlayback");
    if live {
        let mut first = frame.clone();
        first.index = Some(0);
        first.duration = None;
        first.set_script(Some("_global.isLivePreview = true;"));
        first.elements = Some(ide_model::List::new("elements"));
        frames.push(first);
        frame.index = Some(1);
        frame.set_script(Some("stop();"));
    } else {
        frame.index = Some(0);
        frame.set_script(None);
    }
    frame.duration = None;
    let mut els = ide_model::List::new("elements");
    els.push(PageElement::SymbolInstance(placed));
    frame.elements = Some(els);
    frames.push(frame);
    layer.frames = Some(frames);
    layer.layer_type = None;
    layer.visible = None;
    let mut layers = ide_model::List::new("layers");
    layers.push(layer);
    tl.layers = Some(layers);
    d.dom.width = Some(f64::from(size.0));
    d.dom.height = Some(f64::from(size.1));
    let p = publish(Arc::new(d), opts);
    if p.messages.iter().any(|m| m.error) {
        return None;
    }
    Some(ComponentPreview {
        swf: p.swf,
        origin: (m[4] + x0, m[5] + y0),
        size,
    })
}

/// [`component_preview`] of an ActionScript 3.0 UI component's instance: a movie of the
/// component's box (its symbol's first frame, the avatar, through the instance's matrix) with
/// the instance alone on the stage, the library kept.
pub(crate) fn as3_component_preview(
    doc: &Document,
    inst: &ide_model::element::SymbolInstance,
    opts: &Options,
) -> Option<ComponentPreview> {
    let name = inst.library_item_name.clone()?;
    let mut r = ide_render::Renderer::new(Arc::new(doc.clone()));
    let [l, t, rr, b] = r
        .timeline_bounds(&TimelineRef::Symbol(name), 0, true)?
        .map(|v| v / 20.0);
    let m = inst
        .matrix
        .as_ref()
        .and_then(|w| w.get())
        .map_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |m| m.values());
    let corners =
        [(l, t), (rr, t), (rr, b), (l, b)].map(|(x, y)| (m[0] * x + m[2] * y, m[1] * x + m[3] * y));
    let x0 = corners.iter().map(|c| c.0).fold(f64::MAX, f64::min) - PREVIEW_MARGIN;
    let y0 = corners.iter().map(|c| c.1).fold(f64::MAX, f64::min) - PREVIEW_MARGIN;
    let x1 = corners.iter().map(|c| c.0).fold(f64::MIN, f64::max) + PREVIEW_MARGIN;
    let y1 = corners.iter().map(|c| c.1).fold(f64::MIN, f64::max) + PREVIEW_MARGIN;
    let (x0, y0) = (x0.floor(), y0.floor());
    let size = (
        ((x1 - x0).ceil()).max(1.0) as u32,
        ((y1 - y0).ceil()).max(1.0) as u32,
    );
    let mut d = doc.clone();
    let mut placed = inst.clone();
    let mut pm = placed
        .matrix
        .as_ref()
        .and_then(|w| w.get())
        .cloned()
        .unwrap_or_default();
    pm.tx = Some(-x0);
    pm.ty = Some(-y0);
    placed.matrix = Some(ide_model::node::Wrapped::new("matrix", pm));
    let tls = d.dom.timelines.as_mut()?;
    tls.items.retain(|i| matches!(i, ide_model::Item::Typed(_)));
    tls.items.truncate(1);
    let tl = tls.iter_mut().next()?;
    let mut layer = tl.layers.as_ref()?.iter().next()?.clone();
    let mut frame = layer.frames.as_ref()?.iter().next()?.clone();
    frame.index = Some(0);
    frame.duration = None;
    frame.set_script(None);
    let mut els = ide_model::List::new("elements");
    els.push(PageElement::SymbolInstance(placed));
    frame.elements = Some(els);
    let mut frames = ide_model::List::new("frames");
    frames.push(frame);
    layer.frames = Some(frames);
    layer.layer_type = None;
    layer.visible = None;
    let mut layers = ide_model::List::new("layers");
    layers.push(layer);
    tl.layers = Some(layers);
    d.dom.width = Some(f64::from(size.0));
    d.dom.height = Some(f64::from(size.1));
    let p = publish(Arc::new(d), opts);
    if p.messages.iter().any(|m| m.error) {
        return None;
    }
    Some(ComponentPreview {
        swf: p.swf,
        origin: (m[4] + x0, m[5] + y0),
        size,
    })
}
