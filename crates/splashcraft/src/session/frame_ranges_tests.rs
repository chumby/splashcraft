//! Tests of `session.rs`.

use super::*;

/// The document: C (empty), B (an oval), A (a rectangle, keyframes
/// at 1 and 11), 20 frames each.
fn base() -> Session {
    let mut s = Session::new("t".into(), ide_model::Document::new_blank("t"), None);
    s.run_jsfl(
        r#"var d = fl.getDocumentDOM(); var tl = d.getTimeline();
            tl.layers[0].name = "A";
            d.addNewRectangle({left: 20, top: 20, right: 120, bottom: 80}, 0);
            tl.addNewLayer("B", "normal", true);
            d.addNewOval({left: 200, top: 20, right: 300, bottom: 120});
            tl.addNewLayer("C", "normal", true);
            tl.insertFrames(19, true, 1);
            tl.currentLayer = 2;
            tl.convertToKeyframes(10, 10);
            tl.currentFrame = 0;"#,
    )
    .unwrap();
    s
}

/// The spans of each layer as the probe's dump wrote them.
fn dump(s: &Session) -> Vec<String> {
    let tl = s.timeline().unwrap();
    tl.layers
        .as_ref()
        .unwrap()
        .iter()
        .map(|l| {
            let spans: Vec<String> = l
                .frames
                .iter()
                .flat_map(|f| f.iter())
                .map(|f| {
                    let n = f.elements.as_ref().map_or(0, |e| e.len());
                    let e = if n > 0 {
                        format!(" e{n}")
                    } else {
                        String::new()
                    };
                    format!("[{}+{}{e}]", f.index.unwrap_or(0), f.duration())
                })
                .collect();
            format!(
                "{}: {}",
                l.name.clone().unwrap_or_default(),
                spans.join(" ")
            )
        })
        .collect()
}

fn run(a: FrameAction, ranges: &[(usize, u32, u32)], at: u32) -> Vec<String> {
    let mut s = base();
    assert_eq!(
        dump(&s),
        ["C: [0+20]", "B: [0+20 e1]", "A: [0+10 e1] [10+10 e1]"]
    );
    s.put_frame_ranges(ranges.to_vec());
    s.current_mut().frame = at;
    assert!(s.multi_frames().is_some());
    s.frame_action(a).unwrap();
    // The ranges stay selected.
    assert_eq!(s.frame_ranges(), ranges);
    dump(&s)
}

/// Each command on several ranges, as legacy 5.5 did it.
#[test]
fn commands_as_legacy() {
    let r1 = [(1, 2, 5), (2, 3, 12), (2, 13, 15)];
    let r2 = [(1, 2, 15), (2, 2, 3), (2, 4, 12), (2, 13, 15)];
    assert_eq!(
        run(FrameAction::InsertFrame, &r1, 14),
        ["C: [0+20]", "B: [0+23 e1]", "A: [0+21 e1] [21+10 e1]"]
    );
    assert_eq!(
        run(FrameAction::InsertKeyframe, &r2, 12),
        [
            "C: [0+20]",
            "B: [0+12 e1] [12+8 e1]",
            "A: [0+10 e1] [10+2 e1] [12+8 e1]"
        ]
    );
    assert_eq!(
        run(
            FrameAction::InsertBlankKeyframe,
            &[(1, 2, 10), (2, 2, 4), (2, 5, 9)],
            4
        ),
        [
            "C: [0+20]",
            "B: [0+4 e1] [4+16]",
            "A: [0+4 e1] [4+6] [10+10 e1]"
        ]
    );
    assert_eq!(
        run(FrameAction::RemoveFrames, &r2, 12),
        ["C: [0+20]", "B: [0+7 e1]", "A: [0+4 e1] [4+7 e1]"]
    );
    assert_eq!(
        run(FrameAction::ClearFrames, &r1, 14),
        [
            "C: [0+20]",
            "B: [0+2 e1] [2+3] [5+15 e1]",
            "A: [0+3 e1] [3+9] [12+1 e1] [13+2] [15+5 e1]"
        ]
    );
    let keys = |blank: bool| {
        let e = if blank { "" } else { " e1" };
        let b: Vec<String> = (2..14).map(|f| format!("[{f}+1{e}]")).collect();
        let a: Vec<String> = (4..10).map(|f| format!("[{f}+1{e}]")).collect();
        [
            "C: [0+20]".to_string(),
            format!("B: [0+2 e1] {} [14+6{e}]", b.join(" ")),
            format!(
                "A: [0+2 e1] [2+2{e}] {} [10+1 e1] [11+2{e}] [13+1{e}] [14+6{e}]",
                a.join(" ")
            ),
        ]
    };
    assert_eq!(run(FrameAction::ConvertToKeyframes, &r2, 12), keys(false));
    assert_eq!(
        run(FrameAction::ConvertToBlankKeyframes, &r2, 12),
        keys(true)
    );
}

/// Cmd-click adds a frame as a range of its own and takes a selected one out; the commands legacy
/// 5.5 greys are refused.
#[test]
fn cmd_click_ranges() {
    let mut s = base();
    s.click_frame(1, 2, false);
    s.cmd_click_frame(2, 13);
    s.cmd_click_frame(0, 9);
    assert_eq!(s.frame_ranges(), [(0, 9, 10), (1, 2, 3), (2, 13, 14)]);
    assert_eq!((s.selected_layer, s.current().frame), (Some(0), 9));
    s.cmd_click_frame(1, 2);
    assert_eq!(s.frame_ranges(), [(0, 9, 10), (2, 13, 14)]);
    s.cmd_add_frames((1, 1), (16, 20));
    assert_eq!(s.frame_ranges(), [(0, 9, 10), (1, 16, 20), (2, 13, 14)]);
    assert!(!s.frame_action_enabled(FrameAction::CopyFrames));
    assert!(!s.frame_action_enabled(FrameAction::ClassicTween));
    assert!(s.frame_action_enabled(FrameAction::ClearFrames));
    assert!(s.frame_action(FrameAction::Reverse).is_err());
    // Out of the middle of a range: two left.
    s.cmd_click_frame(1, 18);
    assert_eq!(
        s.frame_ranges(),
        [(0, 9, 10), (1, 16, 18), (1, 19, 20), (2, 13, 14)]
    );
    // A plain click: one frame again.
    s.click_frame(1, 5, false);
    assert!(s.multi_frames().is_none());
    // Ranges forming one rectangle are one.
    s.put_frame_ranges(vec![(0, 3, 6), (1, 3, 6)]);
    assert!(s.multi_frames().is_none());
    assert_eq!(
        s.frame_sel,
        Some(FrameSel {
            layers: (0, 1),
            frames: (3, 6)
        })
    );
}
