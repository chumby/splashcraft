//! Cmd/Ctrl-drag of a span's last frame (`frames::Op::SpanEnd`) against legacy 5.5's results.

use ide_command::frames::{self, Op};
use ide_model::{Document, TimelineRef};

fn run(doc: &mut Document, op: Op) {
    let c = frames::apply(doc, &TimelineRef::Scene(0), &[0], &op, 0).unwrap();
    ide_command::apply(doc, &c).unwrap();
}

/// Layer 1's spans as (first frame, duration), 0-based.
fn spans(doc: &Document) -> Vec<(u32, u32)> {
    let tl = doc.scenes().next().unwrap();
    let layer = tl.layers.as_ref().unwrap().iter().next().unwrap();
    layer
        .frames
        .iter()
        .flat_map(|l| l.iter())
        .map(|f| (f.index.unwrap_or(0), f.duration()))
        .collect()
}

/// A keyframe spanning frames 1–5, and with `second` a keyframe at 6 spanning to 8.
fn doc(second: bool) -> Document {
    let mut d = Document::new_blank("t.fla");
    run(&mut d, Op::InsertFrames { n: 4, at: 0 });
    if second {
        run(&mut d, Op::InsertKeyframe(5));
        run(&mut d, Op::InsertFrames { n: 2, at: 5 });
    }
    d
}

#[test]
fn span_end_as_legacy() {
    // The last span grows (5 → 10) and shrinks (10 → 7).
    let mut d = doc(false);
    assert_eq!(spans(&d), [(0, 5)]);
    run(&mut d, Op::SpanEnd(4, 9));
    assert_eq!(spans(&d), [(0, 10)]);
    run(&mut d, Op::SpanEnd(9, 6));
    assert_eq!(spans(&d), [(0, 7)]);
    // Followed by a keyframe: the boundary moves, the next keyframe keeps a frame.
    let mut d = doc(true);
    assert_eq!(spans(&d), [(0, 5), (5, 3)]);
    run(&mut d, Op::SpanEnd(4, 6));
    assert_eq!(spans(&d), [(0, 7), (7, 1)]);
    let mut d = doc(true);
    run(&mut d, Op::SpanEnd(4, 9));
    assert_eq!(spans(&d), [(0, 7), (7, 1)]);
    // Never before the span's own keyframe.
    let mut d = doc(true);
    run(&mut d, Op::SpanEnd(4, 0));
    assert_eq!(spans(&d), [(0, 1), (1, 7)]);
}
