//! Playing the Timeline on the stage.

use super::*;

/// The Control menu's playback options (app-wide, as in legacy 5.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlayOptions {
    /// Control ▸ Loop Playback.
    pub looping: bool,
    /// Control ▸ Play All Scenes.
    pub all_scenes: bool,
    /// Control ▸ Enable Simple Frame Actions (ActionScript 1.0 and 2.0 documents).
    pub frame_actions: bool,
}

/// A frame script's action that Enable Simple Frame Actions plays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SimpleAction {
    Stop,
    Play,
    /// `gotoAndPlay` (true) or `gotoAndStop` (false), the argument as written.
    Goto(String, bool),
    NextFrame,
    PrevFrame,
    /// `nextScene()` (1) or `prevScene()` (-1).
    Scene(i64),
}

/// The simple actions in `code`, in order: calls on the timeline itself (`this.` or
/// `_root.` before them allowed); comments and anything else are passed over.
pub fn simple_actions(code: &str) -> Vec<SimpleAction> {
    let mut out = Vec::new();
    for raw in code.lines() {
        let line = raw.split("//").next().unwrap_or("");
        for stmt in line.split(';') {
            let s = stmt.trim();
            let s = s
                .strip_prefix("this.")
                .or_else(|| s.strip_prefix("_root."))
                .unwrap_or(s);
            let Some((name, rest)) = s.split_once('(') else {
                continue;
            };
            let Some(args) = rest.trim_end().strip_suffix(')') else {
                continue;
            };
            let args = args.trim();
            // gotoAndPlay("Scene 2", 5): the frame is the last argument.
            let last = || args.rsplit(',').next().unwrap_or("").trim().to_owned();
            out.push(match name.trim() {
                "stop" if args.is_empty() => SimpleAction::Stop,
                "play" if args.is_empty() => SimpleAction::Play,
                "gotoAndPlay" if !args.is_empty() => SimpleAction::Goto(last(), true),
                "gotoAndStop" if !args.is_empty() => SimpleAction::Goto(last(), false),
                "nextFrame" if args.is_empty() => SimpleAction::NextFrame,
                "prevFrame" if args.is_empty() => SimpleAction::PrevFrame,
                "nextScene" if args.is_empty() => SimpleAction::Scene(1),
                "prevScene" if args.is_empty() => SimpleAction::Scene(-1),
                _ => continue,
            });
        }
    }
    out
}

impl Session {
    pub fn frame_count(&self) -> u32 {
        self.timeline().map_or(1, |t| t.frame_count().max(1))
    }

    pub fn set_frame(&mut self, f: u32) {
        let n = self.frame_count();
        let f = f.min(n - 1);
        if f != self.current().frame {
            // Another frame: out of a group being edited.
            self.exit_group();
            self.selection.clear();
            // A raw shape's part too: it isn't shown any more.
            self.drop_parts();
        }
        self.current_mut().frame = f;
    }

    pub fn step(&mut self, delta: i64) {
        let n = i64::from(self.frame_count());
        // It stops at the ends.
        let f = (i64::from(self.current().frame) + delta).clamp(0, (n - 1).max(0));
        self.set_frame(f as u32);
    }

    /// Advances playback by `dt` seconds at the document's frame rate, as the Control
    /// menu's options say.
    pub fn tick(&mut self, dt: f64, opts: PlayOptions) -> bool {
        if !self.playing {
            return false;
        }
        let fps = self.doc.dom.frame_rate().max(0.01);
        self.play_clock += dt;
        let mut changed = false;
        while self.playing && self.play_clock >= 1.0 / fps {
            self.play_clock -= 1.0 / fps;
            self.play_step(opts);
            changed = true;
        }
        changed
    }

    /// Control ▸ Play: from the first frame when at the end without Loop Playback.
    pub fn start_playing(&mut self, opts: PlayOptions) {
        if !opts.looping
            && self.active_loop().is_none()
            && self.current().frame + 1 >= self.frame_count()
        {
            self.set_frame(0);
        }
        self.playing = true;
        self.play_clock = 0.0;
        let c = self.current();
        self.entered.push((c.timeline.clone(), c.frame, false));
    }

    /// One frame of playback: the next frame; at the end the next scene (Play All
    /// Scenes), the start again (Loop Playback) or a stop; then the new frame's simple
    /// actions (Enable Simple Frame Actions).
    pub fn play_step(&mut self, opts: PlayOptions) {
        let n = self.frame_count();
        let f = self.current().frame;
        let tl = self.current().timeline.clone();
        let scene = match self.current().timeline {
            TimelineRef::Scene(i) if self.path.len() == 1 => Some(i),
            _ => None,
        };
        let scenes = self.scene_names().len();
        if let Some((a, b)) = self.active_loop() {
            // The Loop button: inside the range, from its start when past it or before it.
            self.set_frame(if f >= a && f < b { f + 1 } else { a });
        } else if f + 1 < n {
            self.set_frame(f + 1);
        } else if let Some(i) = scene.filter(|&i| opts.all_scenes && i + 1 < scenes) {
            self.go_to_scene(i + 1);
            self.playing = true;
        } else if opts.looping {
            match scene.filter(|&i| opts.all_scenes && i > 0) {
                Some(_) => {
                    self.go_to_scene(0);
                    self.playing = true;
                }
                None => self.set_frame(0),
            }
        } else {
            self.playing = false;
            return;
        }
        let c = self.current();
        let next = c.timeline == tl && c.frame == f + 1;
        self.entered.push((c.timeline.clone(), c.frame, next));
        if opts.frame_actions && self.as2() {
            self.simple_frame_actions(opts);
        }
    }

    /// The Timeline's Loop button: turned on, the range is the one kept, else the playhead ±7
    /// frames inside the timeline (legacy 5.5: frame 6 gave 1–13, 50 gave 43–57, 29 of 30 gave
    /// 22–30).
    pub fn toggle_loop(&mut self) {
        self.loop_on = !self.loop_on;
        if self.loop_on && self.loop_range.is_none() {
            let (f, last) = (self.current().frame, self.frame_count().saturating_sub(1));
            self.loop_range = Some((f.saturating_sub(7).min(last), (f + 7).min(last)));
        }
    }

    /// The range playback loops over: the Loop button's, when it is on.
    pub fn active_loop(&self) -> Option<(u32, u32)> {
        self.loop_range.filter(|_| self.loop_on)
    }

    /// An ActionScript 1.0 or 2.0 document (Enable Simple Frame Actions applies).
    pub fn as2(&self) -> bool {
        ide_publish::Settings::of(&self.doc).as_version < 3
    }

    /// Enable Simple Frame Actions: the current frame's scripts' `stop()`, `play()`,
    /// `gotoAndPlay`, `gotoAndStop` (a frame number or label), `nextFrame()`,
    /// `prevFrame()`, `nextScene()` and `prevScene()`, in order (the first that moves the
    /// playhead ends them).
    pub(super) fn simple_frame_actions(&mut self, opts: PlayOptions) {
        let f = self.current().frame;
        let Some(tl) = self.doc.timeline(&self.current().timeline) else {
            return;
        };
        let scripts: Vec<String> = tl
            .layers
            .iter()
            .flat_map(|l| l.iter())
            .filter_map(|l| {
                l.frames
                    .iter()
                    .flat_map(|fs| fs.iter())
                    .find(|fr| fr.index.unwrap_or(0) == f)?
                    .script()
            })
            .collect();
        let labels: Vec<(String, u32)> = tl
            .layers
            .iter()
            .flat_map(|l| l.iter())
            .flat_map(|l| l.frames.iter().flat_map(|fs| fs.iter()))
            .filter_map(|fr| Some((fr.name.clone()?, fr.index.unwrap_or(0))))
            .collect();
        for code in scripts {
            for action in simple_actions(&code) {
                let target = |arg: &str| -> Option<u32> {
                    let a = arg.trim();
                    match a.strip_prefix('"').and_then(|x| x.strip_suffix('"')) {
                        Some(label) => labels.iter().find(|(n, _)| n == label).map(|x| x.1),
                        None => a.parse::<u32>().ok().map(|n| n.saturating_sub(1)),
                    }
                };
                let n = self.frame_count();
                match action {
                    SimpleAction::Stop => self.playing = false,
                    SimpleAction::Play => {}
                    SimpleAction::Goto(arg, play) => {
                        if let Some(t) = target(&arg).filter(|&t| t < n) {
                            self.set_frame(t);
                            self.playing = play;
                            return;
                        }
                    }
                    SimpleAction::NextFrame => {
                        self.set_frame((f + 1).min(n - 1));
                        self.playing = false;
                        return;
                    }
                    SimpleAction::PrevFrame => {
                        self.set_frame(f.saturating_sub(1));
                        self.playing = false;
                        return;
                    }
                    SimpleAction::Scene(d) => {
                        if let TimelineRef::Scene(i) = self.current().timeline {
                            let to = i as i64 + d;
                            if to >= 0 && (to as usize) < self.scene_names().len() {
                                let playing = self.playing;
                                self.go_to_scene(to as usize);
                                self.playing = playing && opts.frame_actions;
                            }
                        }
                        return;
                    }
                }
            }
        }
    }

    /// Scene names, in order.
    pub fn scene_names(&self) -> Vec<String> {
        self.doc
            .scenes()
            .enumerate()
            .map(|(i, s)| s.name.clone().unwrap_or_else(|| format!("Scene {}", i + 1)))
            .collect()
    }

    pub fn go_to_scene(&mut self, i: usize) {
        if !self.close_drawings(0, Leave::Scene(i)) {
            return;
        }
        self.selection.clear();
        self.drop_parts();
        self.path = vec![Editing {
            timeline: TimelineRef::Scene(i),
            frame: 0,
            place: None,
            group: None,
        }];
        self.sync_history();
        self.playing = false;
        self.recentre = true;
        self.selected_layer = None;
    }
}
