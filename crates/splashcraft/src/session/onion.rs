//! Onion Skin and Edit Multiple Frames.

use super::*;

/// Onion skinning (Timeline ▸ Onion Skin, Onion Skin Outlines, Edit Multiple Frames, Modify Onion
/// Markers), as in legacy 5.5: the markers span `before` frames before the playhead and `after`
/// after it (Marker Range 2 at first), or fixed frames once anchored.
#[derive(Debug, Clone, PartialEq)]
pub struct OnionSkin {
    pub on: bool,
    pub outlines: bool,
    /// Edit Multiple Frames: the frames between the markers are drawn in full and editable.
    pub multiple: bool,
    pub always_show_markers: bool,
    /// Anchor Markers: the range's first and last frame, fixed.
    pub anchored: Option<(u32, u32)>,
    pub before: u32,
    pub after: u32,
}

impl Default for OnionSkin {
    fn default() -> Self {
        Self {
            on: false,
            outlines: false,
            multiple: false,
            always_show_markers: false,
            anchored: None,
            before: 2,
            after: 2,
        }
    }
}

/// Marker Range All: far enough to reach any frame.
pub const ONION_ALL: u32 = 1 << 24;

impl OnionSkin {
    /// Whether the Timeline header shows the markers.
    pub fn markers_shown(&self) -> bool {
        self.on || self.outlines || self.multiple || self.always_show_markers
    }

    /// The frames between the markers (inclusive), for playhead `cur` of `count` frames.
    pub fn range(&self, cur: u32, count: u32) -> (u32, u32) {
        let last = count.max(1) - 1;
        let (a, b) = self.anchored.unwrap_or((
            cur.saturating_sub(self.before),
            cur.saturating_add(self.after),
        ));
        (a.min(last), b.min(last).max(a.min(last)))
    }

    /// Moves the start (`start`) or end marker to frame `f`.
    pub fn set_marker(&mut self, start: bool, f: u32, cur: u32) {
        if let Some((a, b)) = &mut self.anchored {
            if start {
                *a = f.min(*b);
            } else {
                *b = f.max(*a);
            }
        } else if start {
            self.before = cur.saturating_sub(f.min(cur));
        } else {
            self.after = f.max(cur) - cur;
        }
    }

    /// The frames between the markers, the playhead's (`cur`) among them, with the opacity legacy
    /// 5.5 fades each to: the `i`th of `n` ⌊32 + 64·i/n⌋ of 256 (exact), outlines twice that. Which
    /// of them a layer draws, and what in full, is `ide_render::Onion`'s.
    pub fn frames(&self, cur: u32, count: u32) -> Vec<(u32, f64)> {
        if !(self.on || self.outlines || self.multiple) {
            return Vec::new();
        }
        let (a, b) = self.range(cur, count);
        let n = f64::from(b - a + 1);
        (a..=b)
            .map(|f| {
                let alpha = (32.0 + 64.0 * f64::from(f - a + 1) / n).floor() / 256.0;
                let alpha = match (self.multiple, self.outlines) {
                    (true, _) => 1.0,
                    (_, true) => alpha * 2.0,
                    _ => alpha,
                };
                (f, alpha)
            })
            .collect()
    }
}

impl Session {
    /// The frame the selected things are edited at: the playhead's, or with Edit Multiple Frames
    /// each tween's and armature's first, its keyframe, the one it shows then (later property
    /// keyframes and poses keep their places). Frame 0 stands for that: a span's offsets are
    /// counted from its start.
    pub fn edit_at(&self) -> u32 {
        if self.onion.multiple && !self.playing {
            0
        } else {
            self.current().frame
        }
    }

    /// The frames between the onion markers (with their opacity), and the frames whose
    /// elements can be selected.
    pub fn onion_frames(&self) -> (Vec<(u32, f64)>, Vec<u32>) {
        let cur = self.current().frame;
        let shown = self.onion.frames(cur, self.frame_count());
        let edit = if self.onion.multiple {
            let (a, b) = self.onion.range(cur, self.frame_count());
            (a..=b).collect()
        } else {
            vec![cur]
        };
        (shown, edit)
    }
}
