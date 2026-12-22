//! The Spray Brush and the Deco tool's drawing effects as a stroke or click paints them: their
//! settings (the tools' Properties, as legacy 5.5 starts them), what a stroke
//! makes, and the command that puts it on the timeline. Shared by the app's tools and JSFL's
//! `document.decoPaint` / `sprayPaint` (jsfl-gaps A11).

use ide_model::Document;

use crate::deco2::Made;
use crate::{Command, Error, FramePath};

/// The Deco tool's drawing effects (those SplashCraft has).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DecoEffect {
    #[default]
    VineFill,
    GridFill,
    SymmetryBrush,
    Brush3d,
    BuildingBrush,
    DecoratedBrush,
    FireAnimation,
    FlameBrush,
    FlowerBrush,
    LightningBrush,
    ParticleSystem,
    SmokeAnimation,
    TreeBrush,
}

impl DecoEffect {
    /// Legacy 5.5's Drawing Effect menu, in its order.
    pub const ALL: [(DecoEffect, &'static str); 13] = [
        (DecoEffect::VineFill, "Vine Fill"),
        (DecoEffect::GridFill, "Grid Fill"),
        (DecoEffect::SymmetryBrush, "Symmetry Brush"),
        (DecoEffect::Brush3d, "3D Brush"),
        (DecoEffect::BuildingBrush, "Building Brush"),
        (DecoEffect::DecoratedBrush, "Decorated Brush"),
        (DecoEffect::FireAnimation, "Fire Animation"),
        (DecoEffect::FlameBrush, "Flame Brush"),
        (DecoEffect::FlowerBrush, "Flower Brush"),
        (DecoEffect::LightningBrush, "Lightning Brush"),
        (DecoEffect::ParticleSystem, "Particle System"),
        (DecoEffect::SmokeAnimation, "Smoke Animation"),
        (DecoEffect::TreeBrush, "Tree Brush"),
    ];

    pub fn label(self) -> &'static str {
        Self::ALL.iter().find(|e| e.0 == self).map_or("", |e| e.1)
    }
}

/// The Spray Brush's and the Deco tool's settings (their Properties), as legacy 5.5 starts them.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DecoSettings {
    pub spray: crate::deco::Spray,
    /// The spray's symbol (`None`: the default shape, in `spray_color`).
    pub spray_symbol: Option<String>,
    pub spray_color: String,
    pub effect: DecoEffect,
    pub vine: crate::deco::Vine,
    pub leaf_color: String,
    pub flower_color: String,
    pub branch_color: String,
    pub grid: crate::deco::Grid,
    pub tile_colors: [String; 4],
    pub symmetry: crate::deco::SymmetryMode,
    pub module_color: String,
    pub test_collisions: bool,
    /// The Symmetry Brush's handles (`None`: at the stage's centre).
    pub handles: Option<crate::deco::Handles>,
    /// The procedural scripts' random numbers, kept between strokes as legacy 5.5 keeps them.
    pub rng: crate::deco::Rand,
    pub brush3d: crate::deco2::Brush3d,
    /// Building type (0 random, 1–4 Skyscraper 1–4) and size (1–10).
    pub building: (u32, u32),
    /// Decorated Brush: line style (0–19), colour, pattern size and width (pixels).
    pub decorated: (usize, String, f64, f64),
    pub fire: crate::deco2::Fire,
    /// Flame Brush: size (pixels) and colour.
    pub flame: (f64, String),
    pub flower: crate::deco2::Flower,
    pub lightning: crate::deco2::Lightning,
    pub particles: crate::deco2::Particles,
    pub smoke: crate::deco2::Smoke,
    pub tree: crate::deco2::Tree,
    /// Library symbols in place of the default shapes (`None`: the default shape): Vine
    /// Fill's leaf and flower, Grid Fill's tiles, the Symmetry Brush's module, the 3D
    /// Brush's objects, the Particle System's particles.
    pub vine_symbols: [Option<String>; 2],
    pub tile_symbols: [Option<String>; 4],
    pub module_symbol: [Option<String>; 1],
    pub object_symbols: [Option<String>; 4],
    pub particle_symbols: [Option<String>; 2],
}

impl Default for DecoSettings {
    fn default() -> Self {
        Self {
            spray: Default::default(),
            spray_symbol: None,
            spray_color: "#000000".into(),
            effect: DecoEffect::VineFill,
            vine: Default::default(),
            // (0, 0.85, 0) and (0.9, 0.9, 0) as legacy 5.5 writes them.
            leaf_color: "#00D800".into(),
            flower_color: "#E5E500".into(),
            branch_color: "#00D800".into(),
            grid: Default::default(),
            tile_colors: std::array::from_fn(|_| "#000000".into()),
            symmetry: Default::default(),
            module_color: "#000000".into(),
            test_collisions: true,
            handles: None,
            rng: Default::default(),
            brush3d: Default::default(),
            building: (0, 1),
            decorated: (0, "#000000".into(), 40.0, 20.0),
            fire: Default::default(),
            flame: (2.0, crate::deco2::rgb(1.0, 0.2, 0.0)),
            flower: Default::default(),
            lightning: Default::default(),
            particles: Default::default(),
            smoke: Default::default(),
            tree: Default::default(),
            vine_symbols: Default::default(),
            tile_symbols: Default::default(),
            module_symbol: Default::default(),
            object_symbols: Default::default(),
            particle_symbols: Default::default(),
        }
    }
}

/// What a stroke made: its History label and its elements (on the frame, or a keyframe a
/// frame from the current one for the animated effects).
#[derive(Debug, Clone)]
pub struct Painted {
    pub label: &'static str,
    pub made: Made,
}

/// A Spray Brush stroke (`spray`), or a Deco tool click or stroke, along `points` (stage
/// pixels) on `frame`, with the tools' settings `set` (its random numbers carry on). `None`
/// when it makes nothing.
pub fn paint(
    doc: &Document,
    frame: &FramePath,
    set: &mut DecoSettings,
    spray: bool,
    points: &[(f64, f64)],
) -> Result<Option<Painted>, Error> {
    use crate::deco;
    let Some(&first) = points.first() else {
        return Ok(None);
    };
    let size = (doc.dom.width(), doc.dom.height());
    // The area a fill effect fills: the merge shape's fill clicked, else the stage.
    let map = crate::merge_map(doc, frame);
    let eu = 20.0 * ide_geom::seg::PER_TWIP as f64;
    let faces = map.as_ref().map(ide_geom::Map::faces);
    let fill_at = |p: (f64, f64)| -> u32 {
        match (&map, &faces) {
            (Some(m), Some(f)) => ide_geom::ops::fill_at(m, f, (p.0 * eu, p.1 * eu)),
            _ => 0,
        }
    };
    let clicked = fill_at(first);
    let in_stage = |p: (f64, f64)| p.0 >= 0.0 && p.1 >= 0.0 && p.0 <= size.0 && p.1 <= size.1;
    let inside = |p: (f64, f64)| {
        if clicked == 0 {
            in_stage(p)
        } else {
            fill_at(p) == clicked
        }
    };
    // Slot `k`'s symbol of `slots` as an instance at a copy.
    let symbols = |slots: Vec<Option<String>>| {
        move |k: usize, pl: &deco::Place| -> Option<ide_model::PageElement> {
            let name = slots.get(k)?.as_deref()?;
            deco::instance(doc, name, pl).map(ide_model::PageElement::SymbolInstance)
        }
    };
    let d = set;
    let mut made: Vec<ide_model::PageElement> = Vec::new();
    let label;
    if spray {
        label = "Spray Brush";
        let places = deco::spray(points, &d.spray, size.1, &mut d.rng);
        if places.is_empty() {
            return Ok(None);
        }
        match &d.spray_symbol {
            None => made.push(deco::spray_dots(
                &places,
                &ide_geom::xfl::Paint::solid(&d.spray_color),
            )),
            Some(sym) => {
                let mut members = Vec::new();
                for p in &places {
                    if let Some(i) = deco::instance(doc, sym, p) {
                        members.push(ide_model::PageElement::SymbolInstance(i));
                    }
                }
                made.push(deco::group(members));
            }
        }
    } else {
        match d.effect {
            DecoEffect::VineFill => {
                label = "Deco";
                // Symbols for the leaf and flower: their sizes from their bounds.
                let sized = |n: &Option<String>| {
                    n.as_deref()
                        .and_then(|n| deco::symbol_bounds(doc, n))
                        .map(|b| ((b.2 - b.0).max(1.0), (b.3 - b.1).max(1.0)))
                };
                let mut vine = d.vine.clone();
                vine.leaf_size = sized(&d.vine_symbols[0]);
                vine.flower_size = sized(&d.vine_symbols[1]);
                let g = deco::vine(first, &vine, size, &inside);
                if g.lines.is_empty() {
                    return Ok(None);
                }
                let k = size.1 / 400.0 * d.vine.scale;
                let sym = symbols(d.vine_symbols.to_vec());
                let (branch, leaf, flower) = (
                    ide_geom::xfl::Paint::solid(&d.branch_color),
                    ide_geom::xfl::Paint::solid(&d.leaf_color),
                    ide_geom::xfl::Paint::solid(&d.flower_color),
                );
                let element =
                    |part: &deco::Grown| deco::vine_element(part, &branch, &leaf, &flower, k, &sym);
                if d.vine.animate {
                    // Animate Pattern: the growth a keyframe at a time.
                    let frames = g.frames(d.vine.frame_step, &element);
                    return Ok(Some(Painted {
                        label: "Deco",
                        made: Made::Frames(frames),
                    }));
                }
                made.push(element(&g));
            }
            DecoEffect::GridFill => {
                label = "Deco";
                let tiles = deco::grid(
                    first,
                    &d.grid,
                    (deco::TILE, deco::TILE),
                    &inside,
                    &mut d.rng,
                );
                let w = deco::TILE * d.grid.scale;
                let tile_symbol = symbols(d.tile_symbols.to_vec());
                let mut members = Vec::new();
                for (k, (c, t)) in tiles.iter().enumerate() {
                    let rot = if d.grid.layout == deco::Layout::Floor && k % 2 == 1 {
                        90.0
                    } else {
                        0.0
                    };
                    // A tile's symbol: its instance straight in the fill's group, as legacy 5.5
                    // saves it.
                    let pl = deco::Place {
                        x: c.0,
                        y: c.1,
                        sx: d.grid.scale,
                        sy: d.grid.scale,
                        rot,
                    };
                    if let Some(e) = tile_symbol(*t, &pl) {
                        members.push(e);
                        continue;
                    }
                    let path = deco::square(*c, w, w, rot);
                    let paint = ide_geom::xfl::Paint::solid(&d.tile_colors[*t]);
                    members.push(deco::group(vec![ide_model::PageElement::Shape(
                        deco::filled(path, &paint),
                    )]));
                }
                if members.is_empty() {
                    return Ok(None);
                }
                made.push(deco::group(members));
            }
            DecoEffect::SymmetryBrush => {
                label = "Deco";
                let h = d
                    .handles
                    .unwrap_or_else(|| deco::Handles::at((size.0 / 2.0, size.1 / 2.0)));
                let paint = ide_geom::xfl::Paint::solid(&d.module_color);
                let mut placed: Vec<(f64, f64)> = Vec::new();
                for spot in deco::spots(points, deco::MODULE * 2.5) {
                    let copies = deco::symmetry_copies(spot, d.symmetry, &h);
                    if d.test_collisions
                        && copies.iter().any(|c| {
                            placed.iter().any(|q| {
                                (q.0 - c.x).abs() < deco::MODULE && (q.1 - c.y).abs() < deco::MODULE
                            })
                        })
                    {
                        continue;
                    }
                    placed.extend(copies.iter().map(|c| (c.x, c.y)));
                    made.push(deco::symmetry_element(
                        &copies,
                        &paint,
                        &symbols(d.module_symbol.to_vec()),
                    ));
                }
            }
            other => {
                use crate::deco2 as d2;
                label = "Deco";
                let m = match other {
                    DecoEffect::Brush3d => Made::Static(d2::brush3d(
                        points,
                        &d.brush3d,
                        size.1,
                        &mut d.rng,
                        &symbols(d.object_symbols.to_vec()),
                    )),
                    DecoEffect::BuildingBrush => {
                        Made::Static(d2::building(points, d.building.0, d.building.1, &mut d.rng))
                    }
                    DecoEffect::DecoratedBrush => Made::Static(d2::decorated(
                        points,
                        d.decorated.0,
                        &d.decorated.1,
                        d.decorated.2,
                        d.decorated.3,
                    )),
                    DecoEffect::FireAnimation => d2::fire(first, &d.fire, &mut d.rng),
                    DecoEffect::FlameBrush => {
                        Made::Static(d2::flame(points, d.flame.0, &d.flame.1, &mut d.rng))
                    }
                    DecoEffect::FlowerBrush => {
                        Made::Static(d2::flower(points, &d.flower, &mut d.rng))
                    }
                    DecoEffect::LightningBrush => d2::lightning(points, &d.lightning, &mut d.rng),
                    DecoEffect::ParticleSystem => d2::particles(
                        first,
                        &d.particles,
                        &mut d.rng,
                        &symbols(d.particle_symbols.to_vec()),
                    ),
                    DecoEffect::SmokeAnimation => d2::smoke(first, &d.smoke, &mut d.rng),
                    _ => Made::Static(d2::tree(points, &d.tree, &mut d.rng)),
                };
                match m {
                    Made::Static(v) => made = v,
                    Made::Frames(fs) => {
                        return Ok(Some(Painted {
                            label: "Deco",
                            made: Made::Frames(fs),
                        }));
                    }
                }
            }
        }
    }
    if made.is_empty() {
        return Ok(None);
    }
    Ok(Some(Painted {
        label,
        made: Made::Static(made),
    }))
}

/// The command putting `made` on the timeline: static elements on top of `frame`; an
/// animation from frame `f0` on, a keyframe a frame (the layer made long enough), each with
/// its elements on top of what is there. One step; `None` when there is nothing.
pub fn place(
    doc: &Document,
    frame: &FramePath,
    f0: u32,
    made: Made,
    now: u64,
) -> Result<Option<Command>, Error> {
    use crate::frames::Op;
    let frames = match made {
        Made::Static(els) => {
            if els.is_empty() {
                return Ok(None);
            }
            let mut list = crate::frame_elements(doc, frame)
                .unwrap_or_else(|| ide_model::List::new("elements"));
            list.items
                .extend(els.into_iter().map(ide_model::Item::Typed));
            return Ok(Some(Command::SetElements {
                frame: frame.clone(),
                elements: Some(list),
            }));
        }
        Made::Frames(fs) => fs,
    };
    if frames.is_empty() {
        return Ok(None);
    }
    let tl = frame.timeline.clone();
    let li = frame.layer;
    let n = frames.len() as u32;
    let mut work = doc.clone();
    let mut cmds = Vec::new();
    let count = crate::frames::frame_count_of(&work, &tl, li);
    let mut step = |work: &mut Document, op: &Op| -> Result<(), Error> {
        let c = crate::frames::apply(work, &tl, &[li], op, now)?;
        crate::apply(work, &c)?;
        cmds.push(c);
        Ok(())
    };
    if count < f0 + n {
        step(
            &mut work,
            &Op::InsertFrames {
                n: f0 + n - count,
                at: count.saturating_sub(1),
            },
        )?;
    }
    step(&mut work, &Op::ConvertToKeyframes(f0, f0 + n))?;
    for (i, els) in frames.into_iter().enumerate() {
        let Some(k) = crate::frames::keyframe_index(&work, &tl, li, f0 + i as u32) else {
            continue;
        };
        let fp = FramePath {
            timeline: tl.clone(),
            layer: li,
            keyframe: k,
            group: Vec::new(),
        };
        let mut list =
            crate::frame_elements(&work, &fp).unwrap_or_else(|| ide_model::List::new("elements"));
        list.items
            .extend(els.into_iter().map(ide_model::Item::Typed));
        let c = Command::SetElements {
            frame: fp,
            elements: Some(list),
        };
        crate::apply(&mut work, &c)?;
        cmds.push(c);
    }
    Ok(Some(Command::Batch(cmds)))
}
