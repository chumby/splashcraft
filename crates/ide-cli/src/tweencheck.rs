//! `splashcraft-cli tween-check`: compare `ide-tween`'s classic tweens with the per-frame
//! placements legacy 5.5 published in each document's sibling SWF.
//!
//! Each SWF timeline (the main one and every sprite) is replayed into per-frame display
//! lists. A classic tween is matched to the depth whose matrix equals the tween's start
//! keyframe at its first frame and its end keyframe at the next keyframe; the frames in
//! between are compared.

use crate::corpus::{self, Doc};
use crate::swfrec;
use ide_model::{Document, PageElement, Timeline};
use ide_tween::{Affine, Classic};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Per frame: depth → matrix (pixels).
type Frames = Vec<HashMap<u16, Affine>>;

pub fn run(roots: &[PathBuf], show: usize) -> Result<(), String> {
    let (mut tweens, mut matched, mut frames, mut exact) = (0, 0, 0, 0);
    let mut worst: Vec<(f64, String)> = Vec::new();
    for doc in corpus::find_docs(roots) {
        let Some(swf) = corpus::sibling_swf(&doc) else {
            continue;
        };
        let x = match &doc {
            Doc::Folder(d) => corpus::read_xfl_folder(d).ok(),
            Doc::File(p) => std::fs::read(p)
                .ok()
                .filter(|b| ide_xfl::is_zip(b))
                .and_then(|b| ide_xfl::XflFiles::from_zip(&b).ok()),
        };
        let Some(model) = x.and_then(|x| Document::load(&x).ok()) else {
            continue;
        };
        let ours = our_tweens(&model);
        if ours.is_empty() {
            continue;
        }
        let theirs = swf_timelines(&swf);
        for t in ours {
            tweens += 1;
            let Some(track) = find_track(&theirs, &t) else {
                continue;
            };
            matched += 1;
            let mut err_max = 0.0f64;
            let mut detail = String::new();
            for k in 1..t.duration {
                let Some(m) = track.get(&(t.start + k)) else {
                    continue;
                };
                // The renderer's own tween, so this checks what is drawn.
                let Some(inst) = ide_render::classic_tween(&t.layer, t.guide.as_ref(), &t.frame, k)
                else {
                    continue;
                };
                let p = inst
                    .matrix
                    .as_ref()
                    .and_then(|w| w.get())
                    .map_or(Affine::IDENTITY, |m| Affine::from_array(m.values()));
                frames += 1;
                if std::env::var("TWEEN_TRACE").is_ok_and(|v| t.label.contains(&v)) {
                    let ang = |a: &Affine| a.b.atan2(a.a).to_degrees();
                    eprintln!(
                        "{} +{k}: ours {:.3}° sx {:.4} swf {:.3}° sx {:.4} [{:.4} {:.4} {:.4} {:.4}] pos ours {:.2},{:.2} swf {:.2},{:.2}",
                        t.label,
                        ang(&p),
                        p.a.hypot(p.b),
                        ang(m),
                        m.a.hypot(m.b),
                        m.a,
                        m.b,
                        m.c,
                        m.d,
                        p.tx,
                        p.ty,
                        m.tx,
                        m.ty
                    );
                }
                let e = error(&p, m);
                if e < 1.0 {
                    exact += 1;
                } else if detail.is_empty() {
                    let f = |a: &Affine| {
                        format!(
                            "[{:.4} {:.4} {:.4} {:.4} {:.2} {:.2}]",
                            a.a, a.b, a.c, a.d, a.tx, a.ty
                        )
                    };
                    detail = format!(
                        "\n            frame +{k}/{}: ours {} swf {}\n            start {} end {} pivot {:?} {:?} {}",
                        t.duration,
                        f(&p),
                        f(m),
                        f(&t.m0),
                        f(&t.m1),
                        t.pivot,
                        t.settings,
                        t.extra
                    );
                }
                err_max = err_max.max(e);
            }
            if err_max >= 1.0 {
                worst.push((
                    err_max,
                    format!("{} {}{detail}", doc.path().display(), t.label),
                ));
            }
        }
    }
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!(
        "{tweens} classic tweens, {matched} matched in the SWF; {exact}/{frames} in-between \
         frames within 1 twip and 1/1000 of scale"
    );
    for (e, s) in worst.iter().take(show) {
        println!("  {e:8.1}  {s}");
    }
    Ok(())
}

/// Difference in twips (translation) or thousandths (linear part), whichever is larger.
fn error(a: &Affine, b: &Affine) -> f64 {
    let lin = [a.a - b.a, a.b - b.b, a.c - b.c, a.d - b.d]
        .iter()
        .map(|v| v.abs() * 1000.0)
        .fold(0.0, f64::max);
    let tr = ((a.tx - b.tx).abs().max((a.ty - b.ty).abs())) * 20.0;
    lin.max(tr)
}

struct OurTween {
    label: String,
    start: u32,
    duration: u32,
    m0: Affine,
    m1: Affine,
    pivot: (f64, f64),
    settings: Classic,
    /// Other tween settings not modelled yet (guides, custom ease), for the report.
    extra: String,
    layer: ide_model::Layer,
    guide: Option<ide_model::Layer>,
    frame: ide_model::Frame,
}

fn instance_matrix(e: &PageElement) -> Option<(Affine, (f64, f64))> {
    let (m, tp) = match e {
        PageElement::SymbolInstance(i) => (i.matrix.as_ref(), i.transformation_point.as_ref()),
        _ => return None,
    };
    let m = m
        .and_then(|w| w.get())
        .map_or(Affine::IDENTITY, |m| Affine::from_array(m.values()));
    let p = tp
        .and_then(|w| w.get())
        .map_or((0.0, 0.0), |p| (p.x.unwrap_or(0.0), p.y.unwrap_or(0.0)));
    Some((m, p))
}

fn our_tweens(doc: &Document) -> Vec<OurTween> {
    let mut out = Vec::new();
    let mut visit = |tl: &Timeline, label: &str| {
        for layer in tl.layers.iter().flat_map(|l| l.iter()) {
            let frames: Vec<_> = layer.frames.iter().flat_map(|l| l.iter()).collect();
            for (i, f) in frames.iter().enumerate() {
                if f.tween_type.as_deref() != Some("motion") || f.duration() < 2 {
                    continue;
                }
                let start = f.index.unwrap_or(0);
                let Some(next) = frames.get(i + 1) else {
                    continue;
                };
                if next.index.unwrap_or(0) != start + f.duration() {
                    continue;
                }
                let els: Vec<_> = f.elements.iter().flat_map(|l| l.iter()).collect();
                let nels: Vec<_> = next.elements.iter().flat_map(|l| l.iter()).collect();
                if els.len() != 1 || nels.len() != 1 {
                    continue;
                }
                let (Some((m0, pivot)), Some((m1, _))) =
                    (instance_matrix(els[0]), instance_matrix(nels[0]))
                else {
                    continue;
                };
                let guide = layer
                    .parent_layer_index
                    .and_then(|p| tl.layers.iter().flat_map(|l| l.iter()).nth(p as usize))
                    .filter(|g| g.layer_type.as_deref() == Some("guide"))
                    .cloned();
                let guided = guide.is_some();
                let custom = f
                    .extra
                    .children
                    .iter()
                    .any(|(_, n)| matches!(n, ide_xfl::Node::Element(e) if e.name == "tweens"));
                let extra = format!(
                    "{}{}",
                    if guided { "guided " } else { "" },
                    if custom { "custom-ease" } else { "" }
                );
                out.push(OurTween {
                    extra,
                    layer: layer.clone(),
                    guide,
                    frame: (*f).clone(),
                    label: format!(
                        "{label} layer {:?} frame {}",
                        layer.name.as_deref().unwrap_or(""),
                        start + 1
                    ),
                    start,
                    duration: f.duration(),
                    m0,
                    m1,
                    pivot,
                    settings: ide_tween::xfl::classic_settings(f),
                });
            }
        }
    };
    for s in doc.scenes() {
        visit(s, s.name.as_deref().unwrap_or("scene"));
    }
    for s in doc.symbols.values() {
        if let Some(tl) = s.item.timeline() {
            visit(tl, s.item.name.as_deref().unwrap_or("symbol"));
        }
    }
    out
}

/// The SWF depth track (frame → matrix) that matches a tween's keyframes.
fn find_track(timelines: &[Frames], t: &OurTween) -> Option<HashMap<u32, Affine>> {
    find_track_within(timelines, t, 1.5)
}

/// [`find_track`] matching start and end within `tol` (twips or thousandths).
fn find_track_within(timelines: &[Frames], t: &OurTween, tol: f64) -> Option<HashMap<u32, Affine>> {
    let end = t.start + t.duration;
    for frames in timelines {
        let (Some(a), Some(b)) = (frames.get(t.start as usize), frames.get(end as usize)) else {
            continue;
        };
        for (depth, m) in a {
            if error(m, &t.m0) < tol && b.get(depth).is_some_and(|m| error(m, &t.m1) < tol) {
                let track = (t.start..=end)
                    .filter_map(|f| Some((f, *frames.get(f as usize)?.get(depth)?)))
                    .collect();
                return Some(track);
            }
        }
    }
    None
}

fn swf_timelines(path: &Path) -> Vec<Frames> {
    let Ok(buf) = swfrec::read(path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    replay(&swfrec::tags(&buf), &mut out);
    out
}

fn replay(tags: &[swf::Tag<'_>], out: &mut Vec<Frames>) {
    let mut list: HashMap<u16, Affine> = HashMap::new();
    let mut frames = Vec::new();
    for tag in tags {
        match tag {
            swf::Tag::DefineSprite(s) => replay(&s.tags, out),
            swf::Tag::PlaceObject(p) => {
                let m = p.matrix.map(|m| Affine {
                    a: f64::from(m.a.get()) / 65536.0,
                    b: f64::from(m.b.get()) / 65536.0,
                    c: f64::from(m.c.get()) / 65536.0,
                    d: f64::from(m.d.get()) / 65536.0,
                    tx: f64::from(m.tx.get()) / 20.0,
                    ty: f64::from(m.ty.get()) / 20.0,
                });
                match p.action {
                    swf::PlaceObjectAction::Place(_) => {
                        list.insert(p.depth, m.unwrap_or(Affine::IDENTITY));
                    }
                    swf::PlaceObjectAction::Modify
                    | swf::PlaceObjectAction::Replace(_)
                    | swf::PlaceObjectAction::None => {
                        if let Some(m) = m {
                            list.insert(p.depth, m);
                        }
                    }
                }
            }
            swf::Tag::RemoveObject(r) => {
                list.remove(&r.depth);
            }
            swf::Tag::ShowFrame => frames.push(list.clone()),
            _ => {}
        }
    }
    if !frames.is_empty() {
        out.push(frames);
    }
}

/// `splashcraft-cli motion-check`: motion tweens (legacy 4 and later) against the per-frame
/// placements in each document's SWF (its sibling, or the one named like it in `swf_dir`).
pub fn run_motion(roots: &[PathBuf], swf_dir: Option<&Path>, show: usize) -> Result<(), String> {
    let (mut tweens, mut matched, mut frames, mut exact) = (0, 0, 0, 0);
    let mut worst: Vec<(f64, String)> = Vec::new();
    for doc in corpus::find_docs(roots) {
        let swf = match swf_dir {
            Some(d) => doc
                .path()
                .file_stem()
                .map(|s| d.join(format!("{}.swf", s.to_string_lossy())))
                .filter(|p| p.exists()),
            None => corpus::sibling_swf(&doc),
        };
        let Some(swf) = swf else { continue };
        let x = match &doc {
            Doc::Folder(d) => corpus::read_xfl_folder(d).ok(),
            Doc::File(p) => std::fs::read(p)
                .ok()
                .filter(|b| ide_xfl::is_zip(b))
                .and_then(|b| ide_xfl::XflFiles::from_zip(&b).ok()),
        };
        let Some(model) = x.and_then(|x| Document::load(&x).ok()) else {
            continue;
        };
        let theirs = swf_timelines(&swf);
        let mut visit = |tl: &Timeline, label: &str| {
            for layer in tl.layers.iter().flat_map(|l| l.iter()) {
                for f in layer.frames.iter().flat_map(|l| l.iter()) {
                    if ide_tween::xfl::motion_object(f).is_none() || f.duration() < 2 {
                        continue;
                    }
                    let els: Vec<_> = f.elements.iter().flat_map(|l| l.iter()).collect();
                    let Some((m0, _)) = els.first().and_then(|e| instance_matrix(e)) else {
                        continue;
                    };
                    let mat = |k: u32| {
                        ide_tween::xfl::motion_tween(f, k).map(|i| {
                            i.matrix
                                .as_ref()
                                .and_then(|w| w.get())
                                .map_or(Affine::IDENTITY, |m| Affine::from_array(m.values()))
                        })
                    };
                    let (start, dur) = (f.index.unwrap_or(0), f.duration());
                    let Some(m_end) = mat(dur - 1) else { continue };
                    tweens += 1;
                    let t = OurTween {
                        label: format!("{label} layer {:?} @{start}", layer.name),
                        start,
                        duration: dur - 1,
                        m0,
                        m1: m_end,
                        pivot: (0.0, 0.0),
                        settings: Classic {
                            rotate: ide_tween::Rotate::Auto,
                            scale: true,
                            ease: 0,
                            custom: None,
                            orient: false,
                        },
                        extra: String::new(),
                        layer: layer.clone(),
                        guide: None,
                        frame: f.clone(),
                    };
                    // Legacy 5.5's approximate sine puts its rotations and skews up to 0.3% off.
                    let Some(track) = find_track_within(&theirs, &t, 8.0) else {
                        let fm = |a: &Affine| {
                            format!(
                                "[{:.4} {:.4} {:.4} {:.4} {:.2} {:.2}]",
                                a.a, a.b, a.c, a.d, a.tx, a.ty
                            )
                        };
                        let at_end: Vec<String> = theirs
                            .iter()
                            .filter_map(|fr| fr.get((start + dur - 1) as usize))
                            .flat_map(|d| d.values().map(fm))
                            .collect();
                        worst.push((
                            f64::INFINITY,
                            format!(
                                "{} {} unmatched: start {} ours end {} swf end {:?}",
                                doc.path().display(),
                                t.label,
                                fm(&m0),
                                fm(&m_end),
                                at_end
                            ),
                        ));
                        continue;
                    };
                    matched += 1;
                    let mut err_max = 0.0f64;
                    let mut detail = String::new();
                    for k in 1..dur {
                        let (Some(m), Some(p)) = (track.get(&(start + k)), mat(k)) else {
                            continue;
                        };
                        frames += 1;
                        let e = error(&p, m);
                        if e < 1.0 {
                            exact += 1;
                        } else if detail.is_empty() {
                            let fm = |a: &Affine| {
                                format!(
                                    "[{:.4} {:.4} {:.4} {:.4} {:.2} {:.2}]",
                                    a.a, a.b, a.c, a.d, a.tx, a.ty
                                )
                            };
                            detail = format!("\n      frame +{k}: ours {} swf {}", fm(&p), fm(m));
                        }
                        err_max = err_max.max(e);
                    }
                    worst.push((
                        err_max,
                        format!("{} {}{detail}", doc.path().display(), t.label),
                    ));
                }
            }
        };
        for (i, tl) in model.scenes().enumerate() {
            visit(tl, &format!("scene {i}"));
        }
        for s in model.symbols.values() {
            if let Some(tl) = s.item.timeline() {
                visit(tl, s.item.name.as_deref().unwrap_or(""));
            }
        }
    }
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!(
        "{tweens} motion tweens, {matched} matched in the SWF; {exact}/{frames} frames within 1 \
         twip and 1/1000 of scale"
    );
    for (e, s) in worst.iter().take(show) {
        println!("  {e:8.1}  {s}");
    }
    Ok(())
}
