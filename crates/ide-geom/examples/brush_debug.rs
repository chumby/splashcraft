//! Debugging aid: a brush stroke along a wave at a size (twips): edges, curves, time.
fn main() {
    let pts: Vec<(f64, f64)> = (0..22)
        .map(|i| {
            (
                (25.0 + i as f64 * 12.0) * 20.0,
                (169.0 + 40.0 * (i as f64 / 3.0).sin()) * 20.0,
            )
        })
        .collect();
    for size in std::env::args()
        .skip(1)
        .filter_map(|s| s.parse::<f64>().ok())
    {
        let t = std::time::Instant::now();
        let m = ide_geom::ops::brush(&pts, size, 1);
        let curves = m.edges.iter().filter(|e| e.seg.ctrl.is_some()).count();
        println!(
            "brush {size}: {} edges, {curves} curves, valid {}, {:?}",
            m.edges.len(),
            m.check().is_empty(),
            t.elapsed()
        );
    }
}
