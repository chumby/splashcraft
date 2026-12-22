//! Checks `morph::morph_shape` against the corpus: every shape-tweened keyframe's stored
//! `<MorphShape>` against the one made from it and the next keyframe.
//! `morph_check FLA...`
fn main() {
    let (mut n, mut same, mut fresh) = (0, 0, 0);
    for path in std::env::args().skip(1) {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let Ok(x) = ide_xfl::XflFiles::from_zip(&bytes) else {
            continue;
        };
        let Ok(doc) = ide_model::Document::load(&x) else {
            continue;
        };
        let tls: Vec<&ide_model::Timeline> = doc
            .scenes()
            .chain(doc.symbols.values().filter_map(|s| s.item.timeline()))
            .collect();
        for tl in tls {
            for l in tl.layers.iter().flat_map(|l| l.iter()) {
                let fr: Vec<&ide_model::Frame> = l.frames.iter().flat_map(|f| f.iter()).collect();
                for (k, f) in fr.iter().enumerate() {
                    let Some(want) = &f.morph_shape else { continue };
                    let Some(next) = fr.get(k + 1) else { continue };
                    n += 1;
                    let angular = f.shape_tween_blend.as_deref() == Some("angular");
                    let got = ide_command::morph::morph_shape(f, next, angular);
                    let w = String::from_utf8_lossy(
                        &ide_xfl::xml::XmlDoc::new(want.clone()).to_bytes(),
                    )
                    .into_owned();
                    let g = String::from_utf8_lossy(&ide_xfl::xml::XmlDoc::new(got).to_bytes())
                        .into_owned();
                    // Whether the stored morph's points are the shape's own vertices.
                    let verts: std::collections::BTreeSet<String> = g
                        .split("anchorPointA=\"")
                        .skip(1)
                        .map(|x| x.split('"').next().unwrap_or("").to_owned())
                        .collect();
                    let stored: std::collections::BTreeSet<String> = w
                        .split("anchorPointA=\"")
                        .skip(1)
                        .map(|x| x.split('"').next().unwrap_or("").to_owned())
                        .collect();
                    if verts == stored {
                        fresh += 1;
                    }
                    if norm(&w) == norm(&g) {
                        same += 1;
                    } else if std::env::var_os("SHOW").is_some() {
                        println!(
                            "== {path} {}\n-- want\n{}\n-- got\n{}",
                            tl.name.clone().unwrap_or_default(),
                            norm(&w),
                            norm(&g)
                        );
                    }
                }
            }
        }
    }
    println!("{same} of {n} morphs as stored; {fresh} use the shape's own vertices");
}

fn norm(s: &str) -> String {
    s.split('<')
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('?'))
        .map(|l| format!("<{l}"))
        .collect::<Vec<_>>()
        .join("\n")
}
