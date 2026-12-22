//! The define tags of `[Embed]` assets (`as3c::Reply::embeds`): as3c compiles the asset classes,
//! the publisher writes the data they are linked to (Flex's transcoders, as legacy 5.5 runs
//! them).
//!
//! Written: binary data and whole SWFs (DefineBinaryData), JPEG (DefineBitsJPEG2, the file as
//! it is), PNG and GIF (DefineBitsLossless2), an image with `smoothing` or a scale grid (the
//! bitmap, a shape filled with it and a sprite placing the shape, plus DefineScalingGrid), MP3
//! (DefineSound), SVG (a DefineShape3 per path in a sprite: solid paints; a gradient's first
//! colour), fonts (DefineFont3 + DefineFontName, or DefineFont4 with an OpenType CFF subset),
//! SWF symbols (the symbol and what it uses, written again as Flex does).

use as3c::EmbedKind;

/// One asset's define tags. `alloc` gives character ids, in the order Flex uses them; the
/// result is the tags and the id the asset's class is linked to.
pub(crate) fn define_tags(
    asset: &as3c::EmbeddedAsset,
    data: &[u8],
    alloc: &mut dyn FnMut() -> u16,
) -> Result<(Vec<u8>, u16), String> {
    let attr = |k: &str| {
        asset
            .attributes
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.as_str())
    };
    match asset.kind {
        // DefineBinaryData: id, a reserved u32, the bytes. Legacy 5.5 writes zeros of the same
        // length instead; SplashCraft writes the data, the
        // user's choice (2026-11-20), so the movie works.
        EmbedKind::BinaryData | EmbedKind::Swf => {
            let id = alloc();
            let mut b = id.to_le_bytes().to_vec();
            b.extend(0u32.to_le_bytes());
            b.extend(data);
            Ok((crate::short_or_long(87, &b), id))
        }
        EmbedKind::Bitmap | EmbedKind::Sprite if is_image(data) => {
            let grid = match (attr("scaleGridTop"), attr("scaleGridBottom"), attr("scaleGridLeft"), attr("scaleGridRight")) {
                (Some(t), Some(b), Some(l), Some(r)) => {
                    let n = |s: &str| s.trim().parse::<i32>().map_err(|_| format!("scale grid value {s:?} is not a number"));
                    Some((n(l)?, n(t)?, n(r)?, n(b)?))
                }
                (None, None, None, None) => None,
                _ => return Err("a scale grid needs scaleGridTop, scaleGridBottom, scaleGridLeft and scaleGridRight".into()),
            };
            let smooth = attr("smoothing").is_some_and(|v| v.trim() == "true");
            let id = alloc();
            let (mut tags, w, h) = bitmap(data, id)?;
            if grid.is_none() && !smooth {
                return Ok((tags, id));
            }
            let shape = alloc();
            let sprite = alloc();
            match grid {
                Some(g) => {
                    tags.extend(grid_shape(shape, id, w, h, g, smooth));
                    tags.extend(sprite_tag(sprite, shape, 10));
                    let (l, t, r, b) = g;
                    tags.extend(scaling_grid(sprite, l * 20, t * 20, r * 20, b * 20));
                }
                None => {
                    tags.extend(image_shape(shape, id, w, h));
                    tags.extend(sprite_tag(sprite, shape, 10));
                }
            }
            Ok((tags, sprite))
        }
        EmbedKind::Sprite if is_svg(data) => {
            let paths = svg_paths(data)?;
            let mut tags = Vec::new();
            let mut shapes = Vec::new();
            for p in &paths {
                let id = alloc();
                tags.extend(svg_shape(id, p));
                shapes.push(id);
            }
            let sprite = alloc();
            tags.extend(sprite_of(sprite, &shapes));
            Ok((tags, sprite))
        }
        _ if data.starts_with(b"FWS") || data.starts_with(b"CWS") => {
            let symbol = attr("symbol")
                .ok_or("a SWF needs symbol= (or mimeType=\"application/octet-stream\")")?;
            swf_symbol(data, symbol, alloc)
        }
        EmbedKind::Font => {
            let name = attr("fontName")
                .or_else(|| attr("fontFamily"))
                .ok_or("a font needs fontName")?
                .to_string();
            let cff = attr("embedAsCFF").is_none_or(|v| v.trim() != "false");
            // Bold and italic as the [Embed] asks (Flex's fontWeight / fontStyle, normal by
            // default), not as the file says: text matches the font by these.
            let bold = attr("fontWeight").is_some_and(|v| v.trim().eq_ignore_ascii_case("bold"));
            let italic = attr("fontStyle").is_some_and(|v| {
                matches!(v.trim().to_ascii_lowercase().as_str(), "italic" | "oblique")
            });
            let id = alloc();
            Ok((
                font(data, id, &name, attr("unicodeRange"), cff, bold, italic)?,
                id,
            ))
        }
        EmbedKind::Sound => {
            let id = alloc();
            Ok((sound(data, id)?, id))
        }
        _ => Err(format!(
            "{:?} assets ({}) are not published yet",
            asset.kind, asset.mime_type
        )),
    }
}

fn is_image(data: &[u8]) -> bool {
    data.starts_with(&[0xFF, 0xD8]) || data.starts_with(b"\x89PNG") || data.starts_with(b"GIF8")
}

/// The bitmap's define tag and its size in pixels.
fn bitmap(data: &[u8], id: u16) -> Result<(Vec<u8>, u32, u32), String> {
    if data.starts_with(&[0xFF, 0xD8]) {
        // DefineBitsJPEG2: the JPEG stream as it is.
        let (w, h) = ide_xfl::bitmap::size(data).ok_or("a JPEG without a size")?;
        let mut b = id.to_le_bytes().to_vec();
        b.extend(data);
        return Ok((long_tag(21, &b), w, h));
    }
    let (w, h, rgba) = if data.starts_with(b"GIF8") {
        gif_rgba(data)?
    } else {
        png_rgba(data)?
    };
    Ok((lossless2(id, w, h, &rgba), w, h))
}

fn png_rgba(data: &[u8]) -> Result<(u32, u32, Vec<[u8; 4]>), String> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(data));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let px = &buf[..info.buffer_size()];
    let rgba: Vec<[u8; 4]> = match info.color_type {
        png::ColorType::Rgba => px.as_chunks::<4>().0.to_vec(),
        png::ColorType::Rgb => px
            .as_chunks::<3>()
            .0
            .iter()
            .map(|c| [c[0], c[1], c[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => px
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| [c[0], c[0], c[0], c[1]])
            .collect(),
        png::ColorType::Grayscale => px.iter().map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return Err("indexed PNG not expanded".into()),
    };
    Ok((info.width, info.height, rgba))
}

/// A GIF's first frame.
fn gif_rgba(data: &[u8]) -> Result<(u32, u32, Vec<[u8; 4]>), String> {
    let mut opts = gif::DecodeOptions::new();
    opts.set_color_output(gif::ColorOutput::RGBA);
    let mut dec = opts
        .read_info(std::io::Cursor::new(data))
        .map_err(|e| e.to_string())?;
    let (w, h) = (u32::from(dec.width()), u32::from(dec.height()));
    let mut canvas = vec![[0u8; 4]; (w * h) as usize];
    if let Some(f) = dec.read_next_frame().map_err(|e| e.to_string())? {
        for y in 0..u32::from(f.height) {
            for x in 0..u32::from(f.width) {
                let (cx, cy) = (x + u32::from(f.left), y + u32::from(f.top));
                if cx < w && cy < h {
                    let s = ((y * u32::from(f.width) + x) * 4) as usize;
                    canvas[(cy * w + cx) as usize] = [
                        f.buffer[s],
                        f.buffer[s + 1],
                        f.buffer[s + 2],
                        f.buffer[s + 3],
                    ];
                }
            }
        }
    }
    Ok((w, h, canvas))
}

/// DefineBitsLossless2 even when opaque, format 5 (ARGB, premultiplied), zlib level 9 (probe
/// aslibs-embed).
fn lossless2(id: u16, w: u32, h: u32, rgba: &[[u8; 4]]) -> Vec<u8> {
    let mut raw = Vec::with_capacity(rgba.len() * 4);
    for p in rgba {
        let a = u32::from(p[3]);
        let pm = |c: u8| {
            if a == 255 {
                c
            } else {
                ((u32::from(c) * a + 127) / 255) as u8
            }
        };
        raw.extend([p[3], pm(p[0]), pm(p[1]), pm(p[2])]);
    }
    let mut b = id.to_le_bytes().to_vec();
    b.push(5);
    b.extend((w as u16).to_le_bytes());
    b.extend((h as u16).to_le_bytes());
    b.extend(ide_deflate::zlib_compress(&raw, 9));
    long_tag(36, &b)
}

/// A tag with the long header whatever its length (Flex writes the DefineBits tags so).
fn long_tag(code: u16, body: &[u8]) -> Vec<u8> {
    let mut out = ((code << 6) | 0x3F).to_le_bytes().to_vec();
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body);
    out
}

fn twips(n: i32) -> swf::Twips {
    swf::Twips::new(n)
}

fn bitmap_fill(bitmap: u16, smooth: bool, repeat: bool) -> swf::FillStyle {
    swf::FillStyle::Bitmap {
        id: bitmap,
        matrix: swf::Matrix {
            a: swf::Fixed16::from_f64(20.0),
            d: swf::Fixed16::from_f64(20.0),
            ..swf::Matrix::IDENTITY
        },
        is_smoothed: smooth,
        is_repeating: repeat,
    }
}

/// Flex's style arrays for bitmap fills: each fill's matrix with an explicit scale and 1-bit
/// translations (a minimal encoder writes 0-bit ones), no line styles.
fn flex_styles(fills: &[swf::FillStyle]) -> Vec<u8> {
    let mut out = vec![fills.len() as u8];
    for f in fills {
        let swf::FillStyle::Bitmap {
            id,
            matrix,
            is_smoothed,
            is_repeating,
        } = f
        else {
            continue;
        };
        out.push(match (is_repeating, is_smoothed) {
            (true, true) => 0x40,
            (false, true) => 0x41,
            (true, false) => 0x42,
            (false, false) => 0x43,
        });
        out.extend(id.to_le_bytes());
        let (sx, sy) = (matrix.a.get(), matrix.d.get());
        let (tx, ty) = (matrix.tx.get(), matrix.ty.get());
        let mut bits: Vec<bool> = Vec::new();
        let mut put = |n: u32, v: i64| {
            for i in (0..n).rev() {
                bits.push((v >> i) & 1 == 1);
            }
        };
        let sb = |v: i64| {
            if v == 0 {
                0
            } else {
                65 - if v < 0 {
                    (!v).leading_zeros()
                } else {
                    v.leading_zeros()
                }
            }
        };
        let ns = sb(i64::from(sx)).max(sb(i64::from(sy)));
        put(1, 1);
        put(5, i64::from(ns));
        put(ns, i64::from(sx));
        put(ns, i64::from(sy));
        put(1, 0);
        let nt = sb(i64::from(tx)).max(sb(i64::from(ty))).max(1);
        put(5, i64::from(nt));
        put(nt, i64::from(tx));
        put(nt, i64::from(ty));
        for c in bits.chunks(8) {
            out.push(
                c.iter()
                    .enumerate()
                    .fold(0u8, |a, (i, &b)| a | (u8::from(b) << (7 - i))),
            );
        }
    }
    out.push(0);
    out
}

/// A shape tag with Flex's style index sizes: SwfEncoder.minBits(count, 0), the bits of
/// count + 1 (2 for one style).
fn flex_shape_tag(s: &swf::Shape, styles: Option<Vec<u8>>) -> Vec<u8> {
    let min_bits = |n: usize| {
        if n == 0 {
            0
        } else {
            usize::BITS - (n + 1).leading_zeros()
        }
    };
    let bits = (
        min_bits(s.styles.fill_styles.len()),
        min_bits(s.styles.line_styles.len()),
    );
    crate::convert::shape_tag_with(s, 10, styles, Some(bits))
}

fn shape(
    id: u16,
    version: u8,
    w: i32,
    h: i32,
    fills: Vec<swf::FillStyle>,
    records: Vec<swf::ShapeRecord>,
) -> Vec<u8> {
    let r = swf::Rectangle {
        x_min: twips(0),
        x_max: twips(w),
        y_min: twips(0),
        y_max: twips(h),
    };
    let s = swf::Shape {
        version,
        id,
        shape_bounds: r,
        edge_bounds: r,
        flags: swf::ShapeFlag::empty(),
        styles: swf::ShapeStyles {
            fill_styles: fills,
            line_styles: Vec::new(),
        },
        shape: records,
    };
    let styles = flex_styles(&s.styles.fill_styles);
    flex_shape_tag(&s, Some(styles))
}

fn mv(x: i32, y: i32) -> swf::ShapeRecord {
    swf::ShapeRecord::StyleChange(Box::new(swf::StyleChangeData {
        move_to: Some(swf::Point::new(twips(x), twips(y))),
        fill_style_0: None,
        fill_style_1: None,
        line_style: None,
        new_styles: None,
    }))
}

fn fills(f0: u32, f1: u32) -> swf::ShapeRecord {
    swf::ShapeRecord::StyleChange(Box::new(swf::StyleChangeData {
        move_to: None,
        fill_style_0: Some(f0),
        fill_style_1: Some(f1),
        line_style: None,
        new_styles: None,
    }))
}

fn line(dx: i32, dy: i32) -> swf::ShapeRecord {
    swf::ShapeRecord::StraightEdge {
        delta: swf::PointDelta::new(twips(dx), twips(dy)),
    }
}

/// A smoothed image: DefineShape, a clipped smoothed bitmap fill over the image's rectangle
/// (as Flex draws it).
fn image_shape(id: u16, bitmap: u16, w: u32, h: u32) -> Vec<u8> {
    let (w, h) = (w as i32 * 20, h as i32 * 20);
    let mut start = mv(w, h);
    if let swf::ShapeRecord::StyleChange(c) = &mut start {
        c.fill_style_1 = Some(1);
    }
    let recs = vec![start, line(-w, 0), line(0, -h), line(w, 0), line(0, h)];
    shape(id, 1, w, h, vec![bitmap_fill(bitmap, true, false)], recs)
}

/// An image with a scale grid: DefineShape4 with the nine cells as fills of the bitmap, drawn
/// as Flex draws them. `g` is (left, top, right, bottom) in
/// pixels.
fn grid_shape(
    id: u16,
    bitmap: u16,
    w: u32,
    h: u32,
    g: (i32, i32, i32, i32),
    smooth: bool,
) -> Vec<u8> {
    let (x1, y1, x2, y2) = (g.0 * 20, g.1 * 20, g.2 * 20, g.3 * 20);
    let (x3, y3) = (w as i32 * 20, h as i32 * 20);
    let recs = vec![
        // The outline, clockwise from the left edge's first cell.
        mv(0, y1),
        fills(0, 1),
        line(0, -y1),
        line(x1, 0),
        fills(0, 2),
        line(x2 - x1, 0),
        fills(0, 3),
        line(x3 - x2, 0),
        line(0, y1),
        fills(0, 6),
        line(0, y2 - y1),
        fills(0, 9),
        line(0, y3 - y2),
        line(-(x3 - x2), 0),
        fills(0, 8),
        line(-(x2 - x1), 0),
        fills(0, 7),
        line(-x1, 0),
        line(0, -(y3 - y2)),
        fills(0, 4),
        line(0, -(y2 - y1)),
        // The two inner columns' edges, then the two inner rows'.
        mv(x1, 0),
        fills(2, 1),
        line(0, y1),
        fills(5, 4),
        line(0, y2 - y1),
        fills(8, 7),
        line(0, y3 - y2),
        mv(x2, 0),
        fills(3, 2),
        line(0, y1),
        fills(6, 5),
        line(0, y2 - y1),
        fills(9, 8),
        line(0, y3 - y2),
        mv(0, y1),
        fills(1, 4),
        line(x1, 0),
        fills(2, 5),
        line(x2 - x1, 0),
        fills(3, 6),
        line(x3 - x2, 0),
        mv(0, y2),
        fills(4, 7),
        line(x1, 0),
        fills(5, 8),
        line(x2 - x1, 0),
        fills(6, 9),
        line(x3 - x2, 0),
    ];
    let fills = (0..9).map(|_| bitmap_fill(bitmap, smooth, true)).collect();
    shape(id, 4, x3, y3, fills, recs)
}

/// A DefineSprite placing `shape` at `depth`, as Flex writes it: no frames and no ShowFrame,
/// the PlaceObject2's identity matrix with an explicit scale and 1-bit translation.
fn sprite_tag(id: u16, shape: u16, depth: u16) -> Vec<u8> {
    let mut place = vec![0x06];
    place.extend(depth.to_le_bytes());
    place.extend(shape.to_le_bytes());
    // HasScale, 18-bit scales of 1.0, no rotation, 1-bit translations of 0.
    place.extend([0xC9, 0x00, 0x00, 0x40, 0x00, 0x01, 0x00]);
    let mut b = id.to_le_bytes().to_vec();
    b.extend(0u16.to_le_bytes());
    b.extend(crate::short_or_long(26, &place));
    b.extend([0, 0]);
    crate::short_or_long(39, &b)
}

fn is_svg(data: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&data[..data.len().min(512)]).to_ascii_lowercase();
    head.contains("<svg") || head.starts_with("<?xml") || data.starts_with(&[0x1f, 0x8b])
}

/// One SVG path, in twips: its subpaths as (start, edges), a fill (RGBA) and a stroke (width in
/// twips, RGBA).
struct SvgPath {
    subpaths: Vec<((i32, i32), Vec<Edge>)>,
    fill: Option<[u8; 4]>,
    stroke: Option<(u16, [u8; 4])>,
}

#[derive(Clone, Copy)]
enum Edge {
    Line(i32, i32),
    Curve(i32, i32, i32, i32),
}

fn rgba(c: usvg::Color, opacity: f32) -> [u8; 4] {
    [
        c.red,
        c.green,
        c.blue,
        (opacity.clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

/// The SVG's paths (text converted to paths), bottom first. Gradient and pattern paints use
/// their first stop's colour; images are left out.
fn svg_paths(data: &[u8]) -> Result<Vec<SvgPath>, String> {
    let tree =
        usvg::Tree::from_data(data, &usvg::Options::default()).map_err(|e| format!("SVG: {e}"))?;
    let mut out = Vec::new();
    collect(tree.root(), &mut out);
    if out.is_empty() {
        return Err("the SVG has no paths".into());
    }
    Ok(out)
}

fn paint_color(p: &usvg::Paint) -> usvg::Color {
    match p {
        usvg::Paint::Color(c) => *c,
        usvg::Paint::LinearGradient(g) => g
            .stops()
            .first()
            .map(|s| s.color())
            .unwrap_or(usvg::Color::black()),
        usvg::Paint::RadialGradient(g) => g
            .stops()
            .first()
            .map(|s| s.color())
            .unwrap_or(usvg::Color::black()),
        usvg::Paint::Pattern(_) => usvg::Color::black(),
    }
}

fn collect(g: &usvg::Group, out: &mut Vec<SvgPath>) {
    for n in g.children() {
        match n {
            usvg::Node::Group(g) => collect(g, out),
            usvg::Node::Text(t) => collect(t.flattened(), out),
            usvg::Node::Image(_) => {}
            usvg::Node::Path(p) => {
                if !p.is_visible() {
                    continue;
                }
                let m = p.abs_transform();
                let tw = |x: f32, y: f32| {
                    let (px, py) = (m.sx * x + m.kx * y + m.tx, m.ky * x + m.sy * y + m.ty);
                    ((px * 20.0).round() as i32, (py * 20.0).round() as i32)
                };
                let mut subpaths: Vec<((i32, i32), Vec<Edge>)> = Vec::new();
                let mut at = (0, 0);
                let mut start = (0, 0);
                for seg in p.data().segments() {
                    use usvg::tiny_skia_path::PathSegment as S;
                    match seg {
                        S::MoveTo(pt) => {
                            at = tw(pt.x, pt.y);
                            start = at;
                            subpaths.push((at, Vec::new()));
                        }
                        S::LineTo(pt) => {
                            let q = tw(pt.x, pt.y);
                            if let Some(s) = subpaths.last_mut() {
                                s.1.push(Edge::Line(q.0 - at.0, q.1 - at.1));
                            }
                            at = q;
                        }
                        S::QuadTo(c, pt) => {
                            let (c, q) = (tw(c.x, c.y), tw(pt.x, pt.y));
                            if let Some(s) = subpaths.last_mut() {
                                s.1.push(Edge::Curve(c.0 - at.0, c.1 - at.1, q.0 - c.0, q.1 - c.1));
                            }
                            at = q;
                        }
                        S::CubicTo(c1, c2, pt) => {
                            // Two quadratics, split at the middle (control points from the
                            // cubic's tangents).
                            let (p0, p1, p2, p3) =
                                (at, tw(c1.x, c1.y), tw(c2.x, c2.y), tw(pt.x, pt.y));
                            let f = |a: (i32, i32)| (a.0 as f64, a.1 as f64);
                            let (a, b, c, d) = (f(p0), f(p1), f(p2), f(p3));
                            let mid = |u: (f64, f64), v: (f64, f64)| {
                                ((u.0 + v.0) / 2.0, (u.1 + v.1) / 2.0)
                            };
                            let (ab, bc, cd) = (mid(a, b), mid(b, c), mid(c, d));
                            let (abc, bcd) = (mid(ab, bc), mid(bc, cd));
                            let m = mid(abc, bcd);
                            let q1 = (a.0 + (ab.0 - a.0) * 1.5, a.1 + (ab.1 - a.1) * 1.5);
                            let q1 =
                                mid(q1, (m.0 + (abc.0 - m.0) * 1.5, m.1 + (abc.1 - m.1) * 1.5));
                            let q2 = (m.0 + (bcd.0 - m.0) * 1.5, m.1 + (bcd.1 - m.1) * 1.5);
                            let q2 = mid(q2, (d.0 + (cd.0 - d.0) * 1.5, d.1 + (cd.1 - d.1) * 1.5));
                            let r = |v: (f64, f64)| (v.0.round() as i32, v.1.round() as i32);
                            let (q1, mp, q2) = (r(q1), r(m), r(q2));
                            if let Some(s) = subpaths.last_mut() {
                                s.1.push(Edge::Curve(
                                    q1.0 - at.0,
                                    q1.1 - at.1,
                                    mp.0 - q1.0,
                                    mp.1 - q1.1,
                                ));
                                s.1.push(Edge::Curve(
                                    q2.0 - mp.0,
                                    q2.1 - mp.1,
                                    p3.0 - q2.0,
                                    p3.1 - q2.1,
                                ));
                            }
                            at = p3;
                        }
                        S::Close => {
                            if at != start
                                && let Some(s) = subpaths.last_mut()
                            {
                                s.1.push(Edge::Line(start.0 - at.0, start.1 - at.1));
                            }
                            at = start;
                        }
                    }
                }
                let fill = p
                    .fill()
                    .map(|f| rgba(paint_color(f.paint()), f.opacity().get()));
                let stroke = p.stroke().map(|s| {
                    let w = (s.width().get() * m.sx.abs().max(m.sy.abs()) * 20.0)
                        .round()
                        .clamp(1.0, 65535.0) as u16;
                    (w, rgba(paint_color(s.paint()), s.opacity().get()))
                });
                if fill.is_some() || stroke.is_some() {
                    out.push(SvgPath {
                        subpaths,
                        fill,
                        stroke,
                    });
                }
            }
        }
    }
}

/// A path as DefineShape3: a solid fill on the inner side of each subpath (fill style 0 when it
/// runs clockwise on the screen, as Flex draws a rectangle),
/// a solid line style for the stroke.
fn svg_shape(id: u16, p: &SvgPath) -> Vec<u8> {
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    let mut records = Vec::new();
    for (start, edges) in &p.subpaths {
        let mut at = *start;
        let mut grow = |q: (i32, i32)| {
            x0 = x0.min(q.0);
            y0 = y0.min(q.1);
            x1 = x1.max(q.0);
            y1 = y1.max(q.1);
        };
        grow(at);
        // Twice the signed area (positive: clockwise with y down).
        let mut area = 0i64;
        for e in edges {
            let d = match *e {
                Edge::Line(dx, dy) => (dx, dy),
                Edge::Curve(a, b, c, d) => {
                    grow((at.0 + a, at.1 + b));
                    (a + c, b + d)
                }
            };
            let q = (at.0 + d.0, at.1 + d.1);
            area += i64::from(at.0) * i64::from(q.1) - i64::from(q.0) * i64::from(at.1);
            at = q;
            grow(at);
        }
        let (f0, f1) = match (p.fill.is_some(), area >= 0) {
            (false, _) => (None, None),
            (true, true) => (Some(1), None),
            (true, false) => (None, Some(1)),
        };
        records.push(swf::ShapeRecord::StyleChange(Box::new(
            swf::StyleChangeData {
                move_to: Some(swf::Point::new(twips(start.0), twips(start.1))),
                fill_style_0: f0,
                fill_style_1: f1,
                line_style: p.stroke.map(|_| 1),
                new_styles: None,
            },
        )));
        for e in edges {
            records.push(match *e {
                Edge::Line(dx, dy) => line(dx, dy),
                Edge::Curve(a, b, c, d) => swf::ShapeRecord::CurvedEdge {
                    control_delta: swf::PointDelta::new(twips(a), twips(b)),
                    anchor_delta: swf::PointDelta::new(twips(c), twips(d)),
                },
            });
        }
    }
    if x0 > x1 {
        (x0, y0, x1, y1) = (0, 0, 0, 0);
    }
    let half = p.stroke.map_or(0, |(w, _)| i32::from(w) / 2);
    let color = |c: [u8; 4]| swf::Color {
        r: c[0],
        g: c[1],
        b: c[2],
        a: c[3],
    };
    let s = swf::Shape {
        version: 3,
        id,
        shape_bounds: swf::Rectangle {
            x_min: twips(x0 - half),
            x_max: twips(x1 + half),
            y_min: twips(y0 - half),
            y_max: twips(y1 + half),
        },
        edge_bounds: swf::Rectangle {
            x_min: twips(x0),
            x_max: twips(x1),
            y_min: twips(y0),
            y_max: twips(y1),
        },
        flags: swf::ShapeFlag::empty(),
        styles: swf::ShapeStyles {
            fill_styles: p
                .fill
                .map(|c| vec![swf::FillStyle::Color(color(c))])
                .unwrap_or_default(),
            line_styles: p
                .stroke
                .map(|(w, c)| {
                    vec![
                        swf::LineStyle::new()
                            .with_width(twips(i32::from(w)))
                            .with_color(color(c)),
                    ]
                })
                .unwrap_or_default(),
        },
        shape: records,
    };
    flex_shape_tag(&s, None)
}

/// A DefineSprite placing `shapes` at depths 1, 2, … (as Flex makes it).
fn sprite_of(id: u16, shapes: &[u16]) -> Vec<u8> {
    let mut b = id.to_le_bytes().to_vec();
    b.extend(0u16.to_le_bytes());
    for (i, &s) in shapes.iter().enumerate() {
        let mut place = vec![0x06];
        place.extend((i as u16 + 1).to_le_bytes());
        place.extend(s.to_le_bytes());
        place.extend([0xC9, 0x00, 0x00, 0x40, 0x00, 0x01, 0x00]);
        b.extend(crate::short_or_long(26, &place));
    }
    b.extend([0, 0]);
    crate::short_or_long(39, &b)
}

/// The code points of a `unicodeRange` (`U+0041-U+005A,U+0061`), or `None` for every
/// character of the font.
fn unicode_range(r: Option<&str>) -> Result<Option<Vec<u32>>, String> {
    let Some(r) = r else { return Ok(None) };
    let num = |s: &str| {
        let s = s.trim();
        let h = s
            .strip_prefix("U+")
            .or_else(|| s.strip_prefix("u+"))
            .unwrap_or(s);
        u32::from_str_radix(h, 16).map_err(|_| format!("unicodeRange: bad code point {s:?}"))
    };
    let mut out = Vec::new();
    for part in r.split(',').filter(|p| !p.trim().is_empty()) {
        match part.split_once('-') {
            Some((a, b)) => out.extend(num(a)?..=num(b)?),
            None => out.push(num(part)?),
        }
    }
    Ok(Some(out))
}

/// A font: DefineFont3 and DefineFontName as Flex's FontBuilder makes them (the space and the
/// range's characters by code, outlines in an em of 1024 × 20, advances, empty bounds and kerning;
/// no DefineFontAlignZones, which needs legacy 5.5's own anti-aliasing library; probe
/// aslibs-embed2, `Main_Font3`), or with `cff` DefineFont4 holding an OpenType CFF subset of the
/// range (ide-cff; Flex's has hints, ours none).
fn font(
    data: &[u8],
    id: u16,
    name: &str,
    range: Option<&str>,
    cff: bool,
    bold: bool,
    italic: bool,
) -> Result<Vec<u8>, String> {
    let face = ttf_parser::Face::parse(data, 0).map_err(|e| format!("font: {e}"))?;
    let mut out = Vec::new();
    let name_c = |s: &str| {
        let mut b = s.as_bytes().to_vec();
        b.push(0);
        b
    };
    let range_codes = || -> Result<Vec<u32>, String> {
        Ok(match unicode_range(range)? {
            Some(r) => r,
            None => {
                let mut all = Vec::new();
                if let Some(cmap) = face.tables().cmap {
                    for st in cmap.subtables {
                        if st.is_unicode() {
                            st.codepoints(|c| all.push(c));
                        }
                    }
                }
                all
            }
        })
    };
    if cff {
        // An OpenType CFF subset (ide-cff), as SWF Player's text engine needs.
        let (otf, _) = ide_cff::subset(data, &range_codes()?)?;
        let mut b = id.to_le_bytes().to_vec();
        b.push(0x04 | if italic { 0x02 } else { 0 } | u8::from(bold));
        b.extend(name_c(name));
        b.extend(otf);
        out.extend(crate::short_or_long(91, &b));
    } else {
        let scale = 20480.0 / f64::from(face.units_per_em());
        let mut codes = range_codes()?;
        codes.push(32);
        codes.retain(|&c| {
            c <= 0xFFFF && char::from_u32(c).is_some_and(|ch| face.glyph_index(ch).is_some())
        });
        codes.sort_unstable();
        codes.dedup();
        let mut glyphs = Vec::new();
        for c in codes {
            let ch = char::from_u32(c).unwrap();
            let g = face.glyph_index(ch).unwrap();
            let mut ob = Outline::new(scale);
            face.outline_glyph(g, &mut ob);
            ob.flush();
            let advance =
                (f64::from(face.glyph_hor_advance(g).unwrap_or(0)) * scale).round() as u16;
            glyphs.push(swf::Glyph {
                shape_records: ob.records,
                code: c as u16,
                advance,
                bounds: Some(swf::Rectangle::default()),
            });
        }
        let layout = swf::FontLayout {
            ascent: (f64::from(face.ascender()) * scale).round() as u16,
            descent: (f64::from(-face.descender()) * scale).round() as u16,
            // OS/2's typographic line gap (Verdana: hhea's is 0, Flex writes 202 units).
            leading: (f64::from(
                face.tables()
                    .os2
                    .map_or(face.line_gap(), |o| o.typographic_line_gap()),
            ) * scale)
                .round() as i16,
            kerning: Vec::new(),
        };
        let mut b = id.to_le_bytes().to_vec();
        b.extend(flex_font3(name, bold, italic, &glyphs, &layout));
        out.extend(crate::short_or_long(75, &b));
    }
    // DefineFontName: the family and the copyright.
    let text = |id: u16| {
        face.names()
            .into_iter()
            .filter(|n| n.name_id == id && n.is_unicode())
            .find_map(|n| n.to_string())
    };
    let family = text(ttf_parser::name_id::FAMILY).unwrap_or_else(|| name.to_string());
    let copyright = text(ttf_parser::name_id::COPYRIGHT_NOTICE).unwrap_or_default();
    let mut b = id.to_le_bytes().to_vec();
    b.extend(name_c(&family));
    b.extend(name_c(&copyright));
    out.extend(crate::short_or_long(88, &b));
    Ok(out)
}

/// Flex's SwfEncoder bit writer (big-endian bits).
#[derive(Default)]
struct FlexBits {
    out: Vec<u8>,
    cur: u8,
    n: u32,
}

impl FlexBits {
    fn bits(&mut self, v: i64, size: u32) {
        for i in (0..size).rev() {
            self.cur = (self.cur << 1) | ((v >> i) & 1) as u8;
            self.n += 1;
            if self.n == 8 {
                self.out.push(self.cur);
                self.cur = 0;
                self.n = 0;
            }
        }
    }

    fn flush(&mut self) {
        if self.n > 0 {
            self.cur <<= 8 - self.n;
            self.out.push(self.cur);
            self.cur = 0;
            self.n = 0;
        }
    }
}

/// SwfEncoder.minBits(number, bits).
fn flex_min_bits(number: i64, mut bits: u32) -> u32 {
    let mut val: i64 = 1;
    let mut x: i64 = 1;
    while val <= number && bits <= 32 {
        val |= x;
        bits += 1;
        x <<= 1;
    }
    bits
}

fn flex_max_abs(v: &[i32]) -> i64 {
    v.iter().map(|&a| i64::from(a).abs()).max().unwrap_or(0)
}

/// TagEncoder.encodeShape for a glyph (one fill style, no line styles).
fn flex_glyph_shape(w: &mut FlexBits, records: &[swf::ShapeRecord]) {
    let (nf, nl) = (flex_min_bits(1, 0), flex_min_bits(0, 0));
    w.bits(i64::from(nf), 4);
    w.bits(i64::from(nl), 4);
    for r in records {
        match r {
            swf::ShapeRecord::StyleChange(c) => {
                w.bits(0, 1);
                w.bits(i64::from(c.new_styles.is_some()), 1);
                w.bits(i64::from(c.line_style.is_some()), 1);
                w.bits(i64::from(c.fill_style_1.is_some()), 1);
                w.bits(i64::from(c.fill_style_0.is_some()), 1);
                w.bits(i64::from(c.move_to.is_some()), 1);
                if let Some(p) = &c.move_to {
                    let (x, y) = (p.x.get(), p.y.get());
                    let n = flex_min_bits(flex_max_abs(&[x, y]), 1);
                    w.bits(i64::from(n), 5);
                    w.bits(i64::from(x), n);
                    w.bits(i64::from(y), n);
                }
                if let Some(f) = c.fill_style_0 {
                    w.bits(i64::from(f), nf);
                }
                if let Some(f) = c.fill_style_1 {
                    w.bits(i64::from(f), nf);
                }
                if let Some(l) = c.line_style {
                    w.bits(i64::from(l), nl);
                }
            }
            swf::ShapeRecord::StraightEdge { delta } => {
                let (dx, dy) = (delta.dx.get(), delta.dy.get());
                let n = flex_min_bits(flex_max_abs(&[dx, dy]), 1).max(2);
                w.bits(1, 1);
                w.bits(1, 1);
                w.bits(i64::from(n - 2), 4);
                if dx == 0 {
                    w.bits(1, 2);
                    w.bits(i64::from(dy), n);
                } else if dy == 0 {
                    w.bits(0, 2);
                    w.bits(i64::from(dx), n);
                } else {
                    w.bits(1, 1);
                    w.bits(i64::from(dx), n);
                    w.bits(i64::from(dy), n);
                }
            }
            swf::ShapeRecord::CurvedEdge {
                control_delta: c,
                anchor_delta: a,
            } => {
                let v = [c.dx.get(), c.dy.get(), a.dx.get(), a.dy.get()];
                let n = flex_min_bits(flex_max_abs(&v), 1).max(2);
                w.bits(1, 1);
                w.bits(0, 1);
                w.bits(i64::from(n - 2), 4);
                for x in v {
                    w.bits(i64::from(x), n);
                }
            }
        }
    }
    w.bits(0, 6);
    w.flush();
}

/// TagEncoder.defineFont2 for a DefineFont3 (after the id): flags, language, the name with
/// its NUL counted, offsets (wide when they need it), glyphs, wide codes, layout.
fn flex_font3(
    name: &str,
    bold: bool,
    italic: bool,
    glyphs: &[swf::Glyph],
    layout: &swf::FontLayout,
) -> Vec<u8> {
    let shapes: Vec<Vec<u8>> = glyphs
        .iter()
        .map(|g| {
            let mut w = FlexBits::default();
            flex_glyph_shape(&mut w, &g.shape_records);
            w.out
        })
        .collect();
    let count = glyphs.len();
    let total: usize = shapes.iter().map(Vec::len).sum();
    let wide = (count + 1) * 2 + total > 0xFFFF;
    let mut b = vec![
        0x80 | if wide { 0x08 } else { 0 } | 0x04 | if italic { 0x02 } else { 0 } | u8::from(bold),
        0,
    ];
    b.push((name.len() + 1) as u8);
    b.extend(name.as_bytes());
    b.push(0);
    b.extend((count as u16).to_le_bytes());
    let osize = if wide { 4 } else { 2 };
    let mut offset = (count + usize::from(count > 0)) * osize;
    let mut offsets = Vec::new();
    for s in &shapes {
        offsets.push(offset);
        offset += s.len();
    }
    if count > 0 {
        offsets.push(offset);
    }
    for o in offsets {
        if wide {
            b.extend((o as u32).to_le_bytes())
        } else {
            b.extend((o as u16).to_le_bytes())
        }
    }
    for s in &shapes {
        b.extend(s);
    }
    for g in glyphs {
        b.extend(g.code.to_le_bytes());
    }
    b.extend((layout.ascent as i16).to_le_bytes());
    b.extend((layout.descent as i16).to_le_bytes());
    b.extend(layout.leading.to_le_bytes());
    for g in glyphs {
        b.extend((g.advance as i16).to_le_bytes());
    }
    for _ in glyphs {
        // encodeRect of the empty rectangle: minBits(0, 1) = 1-bit fields.
        let mut w = FlexBits::default();
        w.bits(1, 5);
        w.bits(0, 4);
        w.flush();
        b.extend(w.out);
    }
    b.extend(0u16.to_le_bytes());
    b
}

/// A glyph outline as shape records in twips of the 1024 em, y down: fill style 1 on the
/// first contour (with line style 0), a move for each next one; each contour from its first
/// point but backwards, as Flex's font transcoder gives them.
struct Outline {
    scale: f64,
    records: Vec<swf::ShapeRecord>,
    at: (i32, i32),
    first: bool,
    /// The open contour's edges: (dx, dy) lines and (cx, cy, ax, ay) curves.
    contour: Vec<Edge>,
}

impl Outline {
    fn new(scale: f64) -> Outline {
        Outline {
            scale,
            records: Vec::new(),
            at: (0, 0),
            first: true,
            contour: Vec::new(),
        }
    }

    fn pt(&self, x: f32, y: f32) -> (i32, i32) {
        (
            (f64::from(x) * self.scale).round() as i32,
            (-f64::from(y) * self.scale).round() as i32,
        )
    }

    fn flush(&mut self) {
        for e in std::mem::take(&mut self.contour).into_iter().rev() {
            self.records.push(match e {
                Edge::Line(dx, dy) => line(-dx, -dy),
                Edge::Curve(cx, cy, ax, ay) => swf::ShapeRecord::CurvedEdge {
                    control_delta: swf::PointDelta::new(twips(-ax), twips(-ay)),
                    anchor_delta: swf::PointDelta::new(twips(-cx), twips(-cy)),
                },
            });
        }
    }
}

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.flush();
        let p = self.pt(x, y);
        let first = std::mem::replace(&mut self.first, false);
        self.records.push(swf::ShapeRecord::StyleChange(Box::new(
            swf::StyleChangeData {
                move_to: Some(swf::Point::new(twips(p.0), twips(p.1))),
                fill_style_0: None,
                fill_style_1: first.then_some(1),
                line_style: first.then_some(0),
                new_styles: None,
            },
        )));
        self.at = p;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        self.contour
            .push(Edge::Line(p.0 - self.at.0, p.1 - self.at.1));
        self.at = p;
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (c, p) = (self.pt(x1, y1), self.pt(x, y));
        self.contour.push(Edge::Curve(
            c.0 - self.at.0,
            c.1 - self.at.1,
            p.0 - c.0,
            p.1 - c.1,
        ));
        self.at = p;
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        // A CFF cubic as two quadratics through its middle.
        let (p0, p1, p2, p3) = (self.at, self.pt(x1, y1), self.pt(x2, y2), self.pt(x, y));
        let m = |a: (i32, i32), b: (i32, i32)| ((a.0 + b.0) / 2, (a.1 + b.1) / 2);
        let (ab, bc, cd) = (m(p0, p1), m(p1, p2), m(p2, p3));
        let mid = m(m(ab, bc), m(bc, cd));
        for (c, e) in [(m(ab, m(ab, bc)), mid), (m(m(bc, cd), cd), p3)] {
            self.contour.push(Edge::Curve(
                c.0 - self.at.0,
                c.1 - self.at.1,
                e.0 - c.0,
                e.1 - c.1,
            ));
            self.at = e;
        }
    }

    fn close(&mut self) {
        self.flush();
    }
}

/// A PlaceObject2 body as Flex's TagEncoder writes it: the flags, depth, character (mapped by
/// `m`), the matrix ([`flex_matrix`]), colour transform ([`flex_cxform`]), ratio, name and clip
/// depth (as Flex writes them, and FLVPlayback's sprites).
fn flex_place_object2(p: &swf::PlaceObject, m: &dyn Fn(u16) -> u16) -> Vec<u8> {
    let (character, moved) = match p.action {
        swf::PlaceObjectAction::Place(id) => (Some(id), false),
        swf::PlaceObjectAction::Replace(id) => (Some(id), true),
        swf::PlaceObjectAction::Modify => (None, true),
        swf::PlaceObjectAction::None => (None, false),
    };
    let mut flags = 0u8;
    for (on, bit) in [
        (p.clip_depth.is_some(), 0x40),
        (p.name.is_some(), 0x20),
        (p.ratio.is_some(), 0x10),
        (p.color_transform.is_some(), 0x08),
        (p.matrix.is_some(), 0x04),
        (character.is_some(), 0x02),
        (moved, 0x01),
    ] {
        if on {
            flags |= bit;
        }
    }
    let mut body = vec![flags];
    body.extend(p.depth.to_le_bytes());
    if let Some(id) = character {
        body.extend(m(id).to_le_bytes());
    }
    if let Some(mx) = &p.matrix {
        body.extend(flex_matrix(mx));
    }
    if let Some(c) = &p.color_transform {
        body.extend(flex_cxform(c));
    }
    if let Some(r) = p.ratio {
        body.extend(r.to_le_bytes());
    }
    if let Some(n) = &p.name {
        body.extend(n.as_bytes());
        body.push(0);
    }
    if let Some(d) = p.clip_depth {
        body.extend(d.to_le_bytes());
    }
    body
}

/// A CXFORMWITHALPHA as Flex writes it: multipliers when any isn't 1, additions when any isn't
/// 0, each SwfEncoder.minBits(the largest magnitude, 1) wide.
fn flex_cxform(c: &swf::ColorTransform) -> Vec<u8> {
    let mult = [
        c.r_multiply.get(),
        c.g_multiply.get(),
        c.b_multiply.get(),
        c.a_multiply.get(),
    ]
    .map(i32::from);
    let add = [c.r_add, c.g_add, c.b_add, c.a_add].map(i32::from);
    let has_mult = mult.iter().any(|&v| v != 256);
    let has_add = add.iter().any(|&v| v != 0);
    let mut used = Vec::new();
    if has_mult {
        used.extend(mult);
    }
    if has_add {
        used.extend(add);
    }
    let n = flex_min_bits(flex_max_abs(&used), 1);
    let mut w = FlexBits::default();
    w.bits(i64::from(has_add), 1);
    w.bits(i64::from(has_mult), 1);
    w.bits(i64::from(n), 4);
    if has_mult {
        for v in mult {
            w.bits(i64::from(v), n);
        }
    }
    if has_add {
        for v in add {
            w.bits(i64::from(v), n);
        }
    }
    w.flush();
    w.out
}

/// A Flex-encoded MATRIX (SwfEncoder.minBits sizes, 1-bit translations at least) of a matrix
/// decoded from a SWF: the scale unless it is 1 (legacy 5.5 leaves it out then, and Flex keeps what
/// it read), the rotation when either is set.
fn flex_matrix(m: &swf::Matrix) -> Vec<u8> {
    let mut w = FlexBits::default();
    let (a, d, b, c) = (m.a.get(), m.d.get(), m.b.get(), m.c.get());
    let has_scale = a != 0x10000 || d != 0x10000;
    w.bits(i64::from(has_scale), 1);
    if has_scale {
        let n = flex_min_bits(flex_max_abs(&[a, d]), 1);
        w.bits(i64::from(n), 5);
        w.bits(i64::from(a), n);
        w.bits(i64::from(d), n);
    }
    let has_rotate = b != 0 || c != 0;
    w.bits(i64::from(has_rotate), 1);
    if has_rotate {
        let n = flex_min_bits(flex_max_abs(&[b, c]), 1);
        w.bits(i64::from(n), 5);
        w.bits(i64::from(b), n);
        w.bits(i64::from(c), n);
    }
    let (tx, ty) = (m.tx.get(), m.ty.get());
    let n = flex_min_bits(flex_max_abs(&[tx, ty]), 1);
    w.bits(i64::from(n), 5);
    w.bits(i64::from(tx), n);
    w.bits(i64::from(ty), n);
    w.flush();
    w.out
}

/// A symbol of a SWF (`[Embed(source="lib.swf", symbol="Name")]`, by its ExportAssets or
/// SymbolClass name) and the characters it uses, with new ids, dependencies first, as Flex's
/// SWF transcoder copies them: shapes and sprites written again with
/// Flex's field sizes, the sprite's PlaceObject2 matrices with 1-bit translations, the
/// symbol's DefineScalingGrid; other tags as the swf crate writes them, actions left out.
fn swf_symbol(
    data: &[u8],
    symbol: &str,
    alloc: &mut dyn FnMut() -> u16,
) -> Result<(Vec<u8>, u16), String> {
    let buf = swf::decompress_swf(data).map_err(|e| format!("SWF: {e}"))?;
    let movie = swf::parse_swf(&buf).map_err(|e| format!("SWF: {e}"))?;
    let mut defs: std::collections::HashMap<u16, &swf::Tag> = Default::default();
    let mut grids: std::collections::HashMap<u16, &swf::Tag> = Default::default();
    let mut named = None;
    for t in &movie.tags {
        if let Some(id) = character_id(t) {
            defs.insert(id, t);
        }
        match t {
            swf::Tag::DefineScalingGrid { id, .. } => {
                grids.insert(*id, t);
            }
            swf::Tag::ExportAssets(list) => {
                for a in list {
                    if a.name.to_str_lossy(swf::UTF_8) == symbol && a.id != 0 {
                        named = Some(a.id);
                    }
                }
            }
            swf::Tag::SymbolClass(list) => {
                for a in list {
                    if a.class_name.to_str_lossy(swf::UTF_8) == symbol && a.id != 0 {
                        named = Some(a.id);
                    }
                }
            }
            _ => {}
        }
    }
    let root = named.ok_or_else(|| format!("{symbol}: no such symbol in the SWF"))?;
    // Dependencies first (post-order), each once.
    let mut order = Vec::new();
    let mut seen = std::collections::HashSet::new();
    fn visit(
        id: u16,
        defs: &std::collections::HashMap<u16, &swf::Tag>,
        seen: &mut std::collections::HashSet<u16>,
        order: &mut Vec<u16>,
    ) -> Result<(), String> {
        if !seen.insert(id) {
            return Ok(());
        }
        let t = defs
            .get(&id)
            .ok_or_else(|| format!("character {id} is not defined in the SWF"))?;
        for d in references(t) {
            visit(d, defs, seen, order)?;
        }
        order.push(id);
        Ok(())
    }
    visit(root, &defs, &mut seen, &mut order)?;
    let map: std::collections::HashMap<u16, u16> =
        order.iter().map(|&old| (old, alloc())).collect();
    let mut out = Vec::new();
    for old in &order {
        out.extend(rewrite(defs[old], &map)?);
        if let Some(swf::Tag::DefineScalingGrid { splitter_rect, .. }) = grids.get(old) {
            let tag = swf::Tag::DefineScalingGrid {
                id: map[old],
                splitter_rect: *splitter_rect,
            };
            swf::write::write_tag(&tag, 10, &mut out).map_err(|e| e.to_string())?;
        }
    }
    Ok((out, map[&root]))
}

fn character_id(t: &swf::Tag) -> Option<u16> {
    use swf::Tag as T;
    Some(match t {
        T::DefineShape(s) => s.id,
        T::DefineSprite(s) => s.id,
        T::DefineBits { id, .. } | T::DefineBitsJpeg2 { id, .. } => *id,
        T::DefineBitsJpeg3(b) => b.id,
        T::DefineBitsLossless(b) => b.id,
        T::DefineButton(b) | T::DefineButton2(b) => b.id,
        T::DefineEditText(e) => e.id(),
        T::DefineText(x) | T::DefineText2(x) => x.id,
        T::DefineFont(f) => f.id,
        T::DefineFont2(f) => f.id,
        T::DefineFont4(f) => f.id,
        T::DefineMorphShape(m) => m.id,
        T::DefineSound(s) => s.id,
        T::DefineBinaryData(b) => b.id,
        T::DefineVideoStream(v) => v.id,
        _ => return None,
    })
}

fn fill_ids(fills: &[swf::FillStyle]) -> Vec<u16> {
    fills
        .iter()
        .filter_map(|f| {
            if let swf::FillStyle::Bitmap { id, .. } = f {
                Some(*id)
            } else {
                None
            }
        })
        .collect()
}

/// The characters a definition uses.
fn references(t: &swf::Tag) -> Vec<u16> {
    use swf::Tag as T;
    let mut out = Vec::new();
    match t {
        T::DefineShape(s) => {
            out.extend(fill_ids(&s.styles.fill_styles));
            for r in &s.shape {
                if let swf::ShapeRecord::StyleChange(c) = r
                    && let Some(st) = &c.new_styles
                {
                    out.extend(fill_ids(&st.fill_styles));
                }
            }
        }
        T::DefineSprite(s) => {
            for t in &s.tags {
                if let T::PlaceObject(p) = t
                    && let swf::PlaceObjectAction::Place(id) | swf::PlaceObjectAction::Replace(id) =
                        p.action
                {
                    out.push(id);
                }
            }
        }
        T::DefineButton(b) | T::DefineButton2(b) => out.extend(b.records.iter().map(|r| r.id)),
        T::DefineEditText(e) => out.extend(e.font_id()),
        T::DefineText(x) | T::DefineText2(x) => {
            out.extend(x.records.iter().filter_map(|r| r.font_id))
        }
        T::DefineMorphShape(m) => {
            out.extend(fill_ids(&m.start.fill_styles));
        }
        _ => {}
    }
    out.retain(|&id| id != 0);
    out.dedup();
    out
}

/// A definition with its ids mapped, written as Flex writes it where that is known.
pub(crate) fn rewrite(
    t: &swf::Tag,
    map: &std::collections::HashMap<u16, u16>,
) -> Result<Vec<u8>, String> {
    use swf::Tag as T;
    let m = |id: u16| map.get(&id).copied().unwrap_or(id);
    let fills = |f: &[swf::FillStyle]| -> Vec<swf::FillStyle> {
        f.iter()
            .map(|f| match f {
                swf::FillStyle::Bitmap {
                    id,
                    matrix,
                    is_smoothed,
                    is_repeating,
                } => swf::FillStyle::Bitmap {
                    id: m(*id),
                    matrix: *matrix,
                    is_smoothed: *is_smoothed,
                    is_repeating: *is_repeating,
                },
                other => other.clone(),
            })
            .collect()
    };
    let mut out = Vec::new();
    match t {
        T::DefineShape(s) => {
            let mut s = (**s).clone();
            s.id = m(s.id);
            // Flex writes DefineShape4's flags as 0.
            s.flags = swf::ShapeFlag::empty();
            s.styles.fill_styles = fills(&s.styles.fill_styles);
            for r in &mut s.shape {
                if let swf::ShapeRecord::StyleChange(c) = r
                    && let Some(st) = &mut c.new_styles
                {
                    st.fill_styles = fills(&st.fill_styles);
                }
            }
            let bitmaps_only = !s.styles.fill_styles.is_empty()
                && s.styles
                    .fill_styles
                    .iter()
                    .all(|f| matches!(f, swf::FillStyle::Bitmap { .. }))
                && s.styles.line_styles.is_empty();
            let styles = bitmaps_only.then(|| flex_styles(&s.styles.fill_styles));
            out.extend(flex_shape_tag(&s, styles));
        }
        T::DefineSprite(sp) => {
            let mut b = m(sp.id).to_le_bytes().to_vec();
            b.extend(sp.num_frames.to_le_bytes());
            for t in &sp.tags {
                match t {
                    T::DoAction(_) | T::DoInitAction { .. } => {}
                    // PlaceObject2 without clip actions, as Flex encodes it.
                    T::PlaceObject(p) if p.version == 2 && p.clip_actions.is_none() => {
                        b.extend(crate::short_or_long(26, &flex_place_object2(p, &m)));
                    }
                    T::PlaceObject(p) => {
                        // Written as it is, then the character id patched where it sits.
                        let mut raw = Vec::new();
                        swf::write::write_tag(t, 10, &mut raw).map_err(|e| e.to_string())?;
                        let h = if raw[0] & 0x3F == 0x3F { 6 } else { 2 };
                        if let swf::PlaceObjectAction::Place(id)
                        | swf::PlaceObjectAction::Replace(id) = p.action
                        {
                            let at = match p.version {
                                1 => Some(h),
                                2 => Some(h + 3),
                                _ => {
                                    // PlaceObject3: two flag bytes, depth, then the class name
                                    // when it has one.
                                    let mut at = h + 4;
                                    if raw[h + 1] & 0x08 != 0 {
                                        at += raw[at..]
                                            .iter()
                                            .position(|&c| c == 0)
                                            .map_or(0, |e| e + 1);
                                    }
                                    Some(at)
                                }
                            };
                            if let Some(at) = at
                                && at + 2 <= raw.len()
                            {
                                raw[at..at + 2].copy_from_slice(&m(id).to_le_bytes());
                            }
                        }
                        b.extend(raw);
                    }
                    other => swf::write::write_tag(other, 10, &mut b).map_err(|e| e.to_string())?,
                }
            }
            // The crate writes the End tag with the others; make sure there is one.
            if !b.ends_with(&[0, 0]) || sp.tags.last().is_some_and(|t| !matches!(t, T::End)) {
                b.extend([0, 0]);
            }
            out.extend(crate::short_or_long(39, &b));
        }
        T::DefineButton2(bt) => {
            let mut bt = (**bt).clone();
            bt.id = m(bt.id);
            for r in &mut bt.records {
                r.id = m(r.id);
            }
            swf::write::write_tag(&T::DefineButton2(Box::new(bt)), 10, &mut out)
                .map_err(|e| e.to_string())?;
        }
        other => {
            // Definitions without references: the id is their first field.
            if !references(other).is_empty() {
                return Err(format!(
                    "{:?} symbols with references are not published yet",
                    std::mem::discriminant(other)
                ));
            }
            let mut raw = Vec::new();
            swf::write::write_tag(other, 10, &mut raw).map_err(|e| e.to_string())?;
            let h = if raw[0] & 0x3F == 0x3F { 6 } else { 2 };
            let code = u16::from_le_bytes([raw[0], raw[1]]) >> 6;
            let old = u16::from_le_bytes([raw[h], raw[h + 1]]);
            raw[h..h + 2].copy_from_slice(&m(old).to_le_bytes());
            let body = raw[h..].to_vec();
            out.extend(if h == 6 && body.len() < 63 {
                crate::short_or_long(code, &body)
            } else {
                raw
            });
        }
    }
    Ok(out)
}

/// DefineScalingGrid with the grid's rectangle in twips (as the swf crate encodes it).
fn scaling_grid(id: u16, l: i32, t: i32, r: i32, b: i32) -> Vec<u8> {
    let tag = swf::Tag::DefineScalingGrid {
        id,
        splitter_rect: swf::Rectangle {
            x_min: twips(l),
            x_max: twips(r),
            y_min: twips(t),
            y_max: twips(b),
        },
    };
    let mut out = Vec::new();
    let _ = swf::write::write_tag(&tag, 10, &mut out);
    out
}

/// DefineSound of an MP3: format 2 at the file's rate, 16-bit, its channels and sample count,
/// a seek of 0, the frames from the first one on (as Flex writes it).
fn sound(data: &[u8], id: u16) -> Result<Vec<u8>, String> {
    // An ID3v2 tag before the frames is skipped.
    let mut start = 0;
    if data.starts_with(b"ID3") && data.len() > 10 {
        let size = data[6..10]
            .iter()
            .fold(0usize, |a, &b| (a << 7) | usize::from(b & 0x7f));
        start = 10 + size;
    }
    let (mut i, mut samples, mut first) = (start, 0u32, None);
    while i + 4 <= data.len() {
        let h = &data[i..i + 4];
        if h[0] != 0xFF || h[1] & 0xE0 != 0xE0 {
            if first.is_none() {
                i += 1;
                continue;
            }
            break;
        }
        let version = (h[1] >> 3) & 3; // 0: 2.5, 2: 2, 3: 1
        let layer = (h[1] >> 1) & 3; // 1: layer III
        let br = usize::from(h[2] >> 4);
        let sr = usize::from((h[2] >> 2) & 3);
        if version == 1 || layer != 1 || br == 0 || br == 15 || sr == 3 {
            return Err("not an MPEG layer III file".into());
        }
        let v1 = version == 3;
        let kbps = if v1 {
            [
                0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
            ][br]
        } else {
            [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160][br]
        };
        let base = [44100u32, 48000, 32000][sr];
        let rate = match version {
            3 => base,
            2 => base / 2,
            _ => base / 4,
        };
        let pad = u32::from((h[2] >> 1) & 1);
        let len = if v1 {
            144 * kbps * 1000 / rate + pad
        } else {
            72 * kbps * 1000 / rate + pad
        } as usize;
        first.get_or_insert((i, rate, h[3] >> 6 != 3));
        samples += if v1 { 1152 } else { 576 };
        i += len.max(1);
    }
    let (from, rate, stereo) = first.ok_or("no MP3 frames")?;
    let code = match rate {
        5512 => 0,
        11025 => 1,
        22050 => 2,
        44100 => 3,
        r => {
            return Err(format!(
                "{r} Hz MP3 cannot be a SWF sound (5512, 11025, 22050 or 44100 Hz)"
            ));
        }
    };
    let mut b = id.to_le_bytes().to_vec();
    b.push((2 << 4) | (code << 2) | 2 | u8::from(stereo));
    b.extend(samples.to_le_bytes());
    b.extend(0i16.to_le_bytes());
    b.extend(&data[from..]);
    Ok(crate::short_or_long(14, &b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(kind: as3c::EmbedKind) -> as3c::EmbeddedAsset {
        as3c::EmbeddedAsset {
            class_name: "Main_A".into(),
            unit_id: Default::default(),
            kind,
            mime_type: "application/octet-stream".into(),
            source: None,
            attributes: Vec::new(),
        }
    }

    #[test]
    fn binary_data() {
        let mut n = 6;
        let (t, id) = define_tags(&asset(as3c::EmbedKind::BinaryData), b"abc", &mut || {
            n += 1;
            n
        })
        .unwrap();
        assert_eq!(id, 7);
        assert_eq!(t, [0xC9, 0x15, 7, 0, 0, 0, 0, 0, b'a', b'b', b'c']);
    }

    #[test]
    fn jpeg_kept() {
        let jpeg = [
            0xFF, 0xD8, 0xFF, 0xC0, 0, 11, 8, 0, 1, 0, 1, 1, 1, 0x11, 0, 0xFF, 0xD9,
        ];
        let (t, _) = define_tags(&asset(as3c::EmbedKind::Bitmap), &jpeg, &mut || 2).unwrap();
        assert_eq!(&t[6..8], &[2, 0]);
        assert_eq!(&t[8..], &jpeg);
        assert_eq!(u16::from_le_bytes([t[0], t[1]]), (21 << 6) | 0x3F);
    }
}
