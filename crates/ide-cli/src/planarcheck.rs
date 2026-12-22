//! `splashcraft-cli planar-check`: build the planar map of every `<DOMShape>` in the corpus and
//! check the planar-map rules (PLAN §8, M4): the edges around each face agree on its fill, and each
//! component's outline agrees with the face around it. Legacy 5.5's own shapes should pass, which
//! tests the face tracing before any editing is built on it.

use crate::corpus::{self, Doc};
use ide_geom::Problem;
use ide_model::XmlNode;
use std::path::PathBuf;

pub fn run(roots: &[PathBuf], show: usize) -> Result<(), String> {
    let (mut docs, mut shapes, mut edges, mut ok) = (0usize, 0usize, 0usize, 0usize);
    let (mut face_fills, mut hole_fills, mut objects_bad) = (0usize, 0usize, 0usize);
    let mut crossing_shapes = 0usize;
    let mut samples: Vec<String> = Vec::new();
    for doc in corpus::find_docs(roots) {
        let x = match &doc {
            Doc::Folder(d) => corpus::read_xfl_folder(d).ok(),
            Doc::File(p) => std::fs::read(p)
                .ok()
                .filter(|b| ide_xfl::is_zip(b))
                .and_then(|b| ide_xfl::XflFiles::from_zip(&b).ok()),
        };
        let Some(x) = x else { continue };
        docs += 1;
        for (path, bytes) in &x.files {
            if !path.ends_with(".xml") {
                continue;
            }
            let Ok(root) = ide_xfl::xml::parse(bytes) else {
                continue;
            };
            let mut n = 0usize;
            root.walk(&mut |e| {
                if e.name != "DOMShape" {
                    return;
                }
                n += 1;
                let s = ide_model::Shape::from_xml(e);
                let m = ide_geom::xfl::from_shape(&s);
                shapes += 1;
                edges += m.edges.len();
                let problems = m.check();
                if problems.is_empty() {
                    ok += 1;
                    return;
                }
                if s.is_drawing_object == Some(true) {
                    objects_bad += 1;
                }
                if matches!(problems[0], Problem::Crossing { .. }) {
                    crossing_shapes += 1;
                }
                for p in &problems {
                    match p {
                        Problem::FaceFills { .. } => face_fills += 1,
                        Problem::HoleFill { .. } => hole_fills += 1,
                        Problem::Crossing { .. } => {}
                    }
                }
                // Merge shapes first: drawing objects imported from Illustrator may overlap.
                if samples.len() < show && s.is_drawing_object != Some(true) {
                    samples.push(format!(
                        "{} {path} shape {n} ({} edges): {:?}",
                        doc.path().display(),
                        m.edges.len(),
                        problems.first()
                    ));
                }
            });
        }
    }
    println!(
        "{docs} documents, {shapes} shapes, {edges} edges; {ok} shapes pass ({:.2}%)",
        100.0 * ok as f64 / shapes.max(1) as f64
    );
    println!(
        "  {} shapes fail ({objects_bad} of them drawing objects): {crossing_shapes} with \
         crossing edges; in the rest, {face_fills} faces with disagreeing edges, {hole_fills} \
         outlines in the wrong face",
        shapes - ok
    );
    for s in &samples {
        println!("    {s}");
    }
    Ok(())
}
