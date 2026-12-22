//! `splashcraft-cli swf-shapes`: list a SWF's shapes and placements (for checking `ide-render`'s
//! conversion against what legacy 5.5 published). Shape records print in the same compact form as
//! `splashcraft-cli tree --records`.

use crate::swfrec;
use ide_render::rec::{DefineShape, FillStyle, ShapeRecord};
use std::path::Path;

pub fn run(path: &Path, records: bool) -> Result<(), String> {
    let buf = swfrec::read(path)?;
    walk(&swfrec::tags(&buf), 0, records);
    Ok(())
}

fn walk(tags: &[swf::Tag<'_>], ind: usize, records: bool) {
    let pad = "  ".repeat(ind);
    let mut frame = 0;
    for tag in tags {
        match tag {
            swf::Tag::DefineShape(s) => {
                println!("{pad}shape {} (DefineShape{})", s.id, s.version);
                print_shape(&swfrec::shape(s), &format!("{pad}  "), records);
            }
            swf::Tag::DefineSprite(s) => {
                println!("{pad}sprite {} ({} frames)", s.id, s.num_frames);
                walk(&s.tags, ind + 1, records);
            }
            // CFLIDE_RAW=1: placements with raw values (16.16 matrix terms, twips, colour
            // transform multipliers and addends, filters), for checking tweens to the unit.
            swf::Tag::PlaceObject(p) if std::env::var_os("CFLIDE_RAW").is_some() => {
                let m = p.matrix.map(|m| {
                    format!(
                        " m {} {} {} {} {} {}",
                        f64::from(m.a.get()),
                        f64::from(m.b.get()),
                        f64::from(m.c.get()),
                        f64::from(m.d.get()),
                        m.tx.get(),
                        m.ty.get()
                    )
                });
                let cx = p.color_transform.map(|c| {
                    let mult = [c.r_multiply, c.g_multiply, c.b_multiply, c.a_multiply]
                        .map(|v| i32::from(v.get()));
                    let add = [c.r_add, c.g_add, c.b_add, c.a_add].map(i32::from);
                    format!(" cx {mult:?} {add:?}")
                });
                let fx = p.filters.as_ref().map(|f| format!(" fx {f:?}"));
                println!(
                    "{pad}  f{frame} d{}{}{}{}",
                    p.depth,
                    m.unwrap_or_default(),
                    cx.unwrap_or_default(),
                    fx.unwrap_or_default()
                );
            }
            swf::Tag::PlaceObject(p) => {
                let what = match p.action {
                    swf::PlaceObjectAction::Place(c) => format!("place {c}"),
                    swf::PlaceObjectAction::Replace(c) => format!("replace {c}"),
                    swf::PlaceObjectAction::Modify | swf::PlaceObjectAction::None => {
                        "modify".into()
                    }
                };
                let m = p.matrix.map(|m| {
                    format!(
                        " [{:.4} {:.4} {:.4} {:.4} {} {}]",
                        f64::from(m.a.get()) / 65536.0,
                        f64::from(m.b.get()) / 65536.0,
                        f64::from(m.c.get()) / 65536.0,
                        f64::from(m.d.get()) / 65536.0,
                        m.tx.get(),
                        m.ty.get()
                    )
                });
                println!(
                    "{pad}  f{frame} depth {} {what}{}{}",
                    p.depth,
                    m.unwrap_or_default(),
                    if p.color_transform.is_some() {
                        " cx"
                    } else {
                        ""
                    }
                );
            }
            swf::Tag::ShowFrame => frame += 1,
            swf::Tag::DefineMorphShape(m) => {
                let v = m.version;
                println!(
                    "{pad}morph {} (DefineMorphShape{v}): {} fills, {} lines, {} start / {} end records",
                    m.id,
                    m.start.fill_styles.len(),
                    m.start.line_styles.len(),
                    m.start.shape.len(),
                    m.end.shape.len()
                );
                if records {
                    println!("{pad}  start{}", path(&swfrec::records(&m.start.shape)));
                    println!("{pad}  end  {}", path(&swfrec::records(&m.end.shape)));
                }
            }
            swf::Tag::DefineText(t) | swf::Tag::DefineText2(t) => print_text(t, &pad, records),
            swf::Tag::DefineFont2(f) => {
                println!(
                    "{pad}font {} {:?} (DefineFont{}) flags {:02x}",
                    f.id,
                    f.name.to_string_lossy(swf::UTF_8).trim_end_matches('\0'),
                    f.version,
                    f.flags.bits()
                );
                // With --records: the layout and each glyph's code, advance and outline
                // bounds (font units: DefineFont3's 20480 per em, DefineFont2's 1024).
                if records {
                    if let Some(l) = &f.layout {
                        println!(
                            "{pad}  ascent {} descent {} leading {}",
                            l.ascent, l.descent, l.leading
                        );
                    }
                    for g in &f.glyphs {
                        let ch = char::from_u32(u32::from(g.code)).unwrap_or('?');
                        let b = glyph_bounds(&g.shape_records)
                            .map_or_else(|| "empty".to_owned(), |b| format!("{b:?}"));
                        println!("{pad}  glyph {ch:?} adv {:?} bounds {b}", g.advance);
                    }
                }
            }
            swf::Tag::ExportAssets(names) => {
                for n in names {
                    println!(
                        "{pad}export {} {:?}",
                        n.id,
                        n.name.to_string_lossy(swf::UTF_8)
                    );
                }
            }
            _ => {}
        }
    }
}

/// Prints a shape's styles and, with `records`, its path in absolute twips.
pub fn print_shape(s: &DefineShape, pad: &str, records: bool) {
    let b = &s.shape_bounds;
    println!(
        "{pad}bounds {} {} {} {}; {} fills, {} lines, {} records",
        b.x_min.0,
        b.y_min.0,
        b.x_max.0,
        b.y_max.0,
        s.styles.fill_styles.len(),
        s.styles.line_styles.len(),
        s.records.len()
    );
    for f in &s.styles.fill_styles {
        match f {
            FillStyle::Solid(c) => {
                println!("{pad}fill solid {:02x}{:02x}{:02x}/{}", c.r, c.g, c.b, c.a)
            }
            other => println!("{pad}fill {other:?}"),
        }
    }
    for l in &s.styles.line_styles {
        println!("{pad}line width {} {:?}", l.width.0, l.fill);
    }
    if !records {
        return;
    }
    let out = path(&s.records);
    println!("{pad}path{out}");
}

/// Prints a `DefineText`: bounds, matrix and, with `records`, each record's font, height,
/// colour, position and advances (twips).
fn print_text(t: &swf::Text, pad: &str, records: bool) {
    let b = &t.bounds;
    println!(
        "{pad}text {} bounds {} {} {} {} matrix tx {} ty {}",
        t.id,
        b.x_min.get(),
        b.y_min.get(),
        b.x_max.get(),
        b.y_max.get(),
        t.matrix.tx.get(),
        t.matrix.ty.get()
    );
    let m = &t.matrix;
    if (m.a.to_f64(), m.b.to_f64(), m.c.to_f64(), m.d.to_f64()) != (1.0, 0.0, 0.0, 1.0) {
        println!(
            "{pad}  matrix a {} b {} c {} d {}",
            m.a.to_f64(),
            m.b.to_f64(),
            m.c.to_f64(),
            m.d.to_f64()
        );
    }
    if !records {
        return;
    }
    for r in &t.records {
        let adv: Vec<String> = r.glyphs.iter().map(|g| g.advance.to_string()).collect();
        println!(
            "{pad}  {}{}{}{} adv {}",
            r.font_id.map_or(String::new(), |f| format!(
                "font {f} h {} ",
                r.height.map_or(0, |h| h.get())
            )),
            r.color.map_or(String::new(), |c| format!(
                "#{:02x}{:02x}{:02x}/{} ",
                c.r, c.g, c.b, c.a
            )),
            r.x_offset
                .map_or(String::new(), |x| format!("x {} ", x.get())),
            r.y_offset
                .map_or(String::new(), |y| format!("y {} ", y.get())),
            adv.join(",")
        );
    }
}

/// A shape's records as a compact path in absolute twips.
fn path(records: &[ShapeRecord]) -> String {
    let (mut x, mut y) = (0, 0);
    let mut out = String::new();
    for r in records {
        match r {
            ShapeRecord::StyleChange(c) => {
                if c.fill_style0.is_some() || c.fill_style1.is_some() || c.line_style.is_some() {
                    out += &format!(
                        " S{}/{}/{}",
                        c.fill_style0.map_or("-".into(), |v| v.to_string()),
                        c.fill_style1.map_or("-".into(), |v| v.to_string()),
                        c.line_style.map_or("-".into(), |v| v.to_string())
                    );
                }
                if let Some(ns) = &c.new_styles {
                    out += " NEW";
                    // The new lists' line widths and fill count, e.g. NEW[f2 w40,20].
                    let w: Vec<String> = ns
                        .line_styles
                        .iter()
                        .map(|l| format!("{}{:?}{:?}", l.width.0, l.start_cap, l.join))
                        .collect();
                    out += &format!("[f{} w{}]", ns.fill_styles.len(), w.join(","));
                }
                if let Some((mx, my)) = c.move_to {
                    (x, y) = (mx.0, my.0);
                    out += &format!(" M{x},{y}");
                }
            }
            ShapeRecord::StraightEdge { dx, dy } => {
                x += dx.0;
                y += dy.0;
                out += &format!(" L{x},{y}");
            }
            ShapeRecord::CurvedEdge {
                control_dx,
                control_dy,
                anchor_dx,
                anchor_dy,
            } => {
                let (cx, cy) = (x + control_dx.0, y + control_dy.0);
                x = cx + anchor_dx.0;
                y = cy + anchor_dy.0;
                out += &format!(" Q{cx},{cy},{x},{y}");
            }
        }
    }
    out
}

/// A glyph outline's bounds `[x0, y0, x1, y1]` (on-curve points and controls).
fn glyph_bounds(records: &[swf::ShapeRecord]) -> Option<[i32; 4]> {
    let (mut x, mut y) = (0i32, 0i32);
    let mut b: Option<[i32; 4]> = None;
    let mut add = |x: i32, y: i32| {
        b = Some(match b {
            None => [x, y, x, y],
            Some(o) => [o[0].min(x), o[1].min(y), o[2].max(x), o[3].max(y)],
        });
    };
    for r in records {
        match r {
            swf::ShapeRecord::StyleChange(c) => {
                if let Some(p) = &c.move_to {
                    x = p.x.get();
                    y = p.y.get();
                    add(x, y);
                }
            }
            swf::ShapeRecord::StraightEdge { delta } => {
                x += delta.dx.get();
                y += delta.dy.get();
                add(x, y);
            }
            swf::ShapeRecord::CurvedEdge {
                control_delta,
                anchor_delta,
            } => {
                x += control_delta.dx.get();
                y += control_delta.dy.get();
                add(x, y);
                x += anchor_delta.dx.get();
                y += anchor_delta.dy.get();
                add(x, y);
            }
        }
    }
    b
}
