//! Test Movie's player on a thread of its own, so a script without an end leaves the program
//! working: the window goes on with the movie as it was last drawn, and can stop the script.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::redraw::Drawn;
use crate::ruffle::TextField;
use crate::{DeviceFonts, FileRequest, Frames, Gpu, MovieMenu, Navigation};
use crate::{RufflePlayer, TestPlayer, wgpu};

/// How long a frame of the window waits for the movie's.
const FRAME: Duration = Duration::from_millis(100);
/// How long it waits for an answer (the right-click menu, List Objects).
const ANSWER: Duration = Duration::from_secs(2);

type Job = Box<dyn FnOnce(&mut RufflePlayer) + Send>;

/// The movie as the thread last left it.
struct State {
    /// The jobs done.
    done: u64,
    /// The thread has ended (a fault in the player).
    dead: bool,
    next_tick: f64,
    texture: wgpu::Texture,
    cursor: egui::CursorIcon,
    frames: Option<Frames>,
    quality: u8,
    text_field: Option<TextField>,
    /// What the movie draws now.
    drawn: Vec<Drawn>,
    /// What has come since the window last took it.
    copied: Option<String>,
    files: Option<FileRequest>,
    navigations: Vec<Navigation>,
}

struct Shared {
    /// What is still to be done doesn't matter any more.
    closing: AtomicBool,
    state: Mutex<State>,
    ready: Condvar,
    /// The traces, also while a script runs.
    output: Arc<Mutex<String>>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Says that the thread has ended, however it did.
struct Ended(Arc<Shared>);

impl Drop for Ended {
    fn drop(&mut self) {
        self.0.state().dead = true;
        self.0.ready.notify_all();
    }
}

/// A [`RufflePlayer`] on its own thread. While that is behind (a script runs long), clicks and
/// keys wait for it, time doesn't pass for the movie and its picture stays.
pub struct MoviePlayer {
    /// (None: closing.)
    jobs: Option<Sender<Job>>,
    thread: Option<std::thread::JoinHandle<()>>,
    sent: u64,
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    texture: wgpu::Texture,
    /// Since when it is behind.
    late: Option<Instant>,
    /// The time that went by meanwhile.
    owed: f64,
    /// [`TestPlayer::drawn`] is asked for.
    watch: bool,
}

impl std::fmt::Debug for MoviePlayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MoviePlayer").finish_non_exhaustive()
    }
}

impl MoviePlayer {
    /// As [`RufflePlayer::new`].
    pub fn new(
        gpu: &Gpu,
        swf: &[u8],
        name: &str,
        folder: Option<&Path>,
        fonts: Option<DeviceFonts>,
        size: (u32, u32),
        scale: f64,
    ) -> Result<Self, String> {
        let (jobs, todo) = channel::<Job>();
        let (tell, told) = channel::<Result<Arc<Shared>, String>>();
        let stop = Arc::new(AtomicBool::new(false));
        let gpu = Gpu {
            instance: gpu.instance.clone(),
            adapter: gpu.adapter.clone(),
            device: gpu.device.clone(),
            queue: gpu.queue.clone(),
        };
        let (swf, name) = (swf.to_vec(), name.to_owned());
        let folder: Option<PathBuf> = folder.map(Path::to_path_buf);
        let flag = stop.clone();
        let thread = std::thread::Builder::new()
            .name("test movie".into())
            .stack_size(32 << 20)
            .spawn(move || {
                ruffle_core::limits::splashcraft_scripts_stop_with(flag);
                let mut p = match RufflePlayer::new(
                    &gpu,
                    &swf,
                    &name,
                    folder.as_deref(),
                    fonts,
                    size,
                    scale,
                ) {
                    Ok(p) => p,
                    Err(e) => {
                        let _ = tell.send(Err(e));
                        return;
                    }
                };
                drop(swf);
                let shared = Arc::new(Shared {
                    closing: AtomicBool::new(false),
                    state: Mutex::new(State {
                        done: 0,
                        dead: false,
                        next_tick: p.time_to_next_tick(),
                        texture: p.texture().clone(),
                        cursor: p.cursor(),
                        frames: p.frames(),
                        quality: p.quality(),
                        text_field: None,
                        copied: None,
                        files: None,
                        navigations: Vec::new(),
                        drawn: Vec::new(),
                    }),
                    ready: Condvar::new(),
                    output: p.output_shared(),
                });
                let _ended = Ended(shared.clone());
                let _ = tell.send(Ok(shared.clone()));
                while let Ok(job) = todo.recv() {
                    if shared.closing.load(Ordering::Relaxed) {
                        break;
                    }
                    job(&mut p);
                    let next = p.time_to_next_tick();
                    let (frames, quality) = (p.frames(), p.quality());
                    let field = p.text_field();
                    let mut s = shared.state();
                    s.next_tick = next;
                    s.texture = p.texture().clone();
                    s.cursor = p.cursor();
                    s.frames = frames;
                    s.quality = quality;
                    s.text_field = field;
                    if let Some(t) = p.take_copied() {
                        s.copied = Some(t);
                    }
                    if let Some(f) = p.take_file_request() {
                        s.files = Some(f);
                    }
                    s.navigations.append(&mut p.take_navigations());
                    s.done += 1;
                    drop(s);
                    shared.ready.notify_all();
                }
            })
            .map_err(|e| e.to_string())?;
        let shared = told.recv().map_err(|_| "The player failed.".to_owned())??;
        let texture = shared.state().texture.clone();
        Ok(Self {
            jobs: Some(jobs),
            thread: Some(thread),
            sent: 0,
            shared,
            stop,
            texture,
            late: None,
            owed: 0.0,
            watch: false,
        })
    }

    fn send(&mut self, job: impl FnOnce(&mut RufflePlayer) + Send + 'static) {
        if (self.jobs.as_ref()).is_some_and(|j| j.send(Box::new(job)).is_ok()) {
            self.sent += 1;
        }
    }

    /// Waits `limit` for all that was sent to be done: whether it is.
    fn wait(&mut self, limit: Duration) -> bool {
        let sent = self.sent;
        let (s, _) = self
            .shared
            .ready
            .wait_timeout_while(self.shared.state(), limit, |s| s.done < sent && !s.dead)
            .unwrap_or_else(PoisonError::into_inner);
        let behind = s.done < sent;
        self.texture = s.texture.clone();
        drop(s);
        if behind {
            self.late.get_or_insert_with(Instant::now);
        } else {
            self.late = None;
        }
        !behind
    }

    /// `f`'s answer, if the movie has one in time.
    fn ask<R: Send + 'static>(
        &mut self,
        f: impl FnOnce(&mut RufflePlayer) -> R + Send + 'static,
    ) -> Option<R> {
        if !self.wait(Duration::ZERO) {
            return None;
        }
        let (tx, rx) = channel();
        self.send(move |p| {
            let _ = tx.send(f(p));
        });
        self.wait(ANSWER);
        rx.try_recv().ok()
    }

    pub fn frames(&self) -> Option<Frames> {
        self.shared.state().frames
    }

    pub fn set_playing(&mut self, play: bool) {
        self.ask(move |p| p.set_playing(play));
    }

    pub fn rewind(&mut self) {
        self.ask(RufflePlayer::rewind);
    }

    pub fn step(&mut self, forward: bool) {
        self.ask(move |p| p.step(forward));
    }

    pub fn set_loop(&mut self, on: bool) {
        self.send(move |p| p.set_loop(on));
    }

    pub fn set_byte_cap(&mut self, cap: Option<u64>) {
        self.send(move |p| p.set_byte_cap(cap));
    }

    pub fn quality(&self) -> u8 {
        self.shared.state().quality
    }

    pub fn set_quality(&mut self, q: u8) {
        self.send(move |p| p.set_quality(q));
    }

    /// As [`RufflePlayer::context_menu`]; while a script runs long, the player's own items.
    pub fn context_menu(&mut self) -> MovieMenu {
        let own = || MovieMenu {
            items: Vec::new(),
            builtins: Some(crate::BuiltIns {
                zoom: true,
                quality: true,
                play: true,
                loop_: true,
                rewind: true,
                forward_and_back: true,
                print: true,
            }),
        };
        self.ask(RufflePlayer::context_menu).unwrap_or_else(own)
    }

    pub fn menu_item(&mut self, index: usize) {
        self.send(move |p| p.menu_item(index));
    }

    pub fn list_objects(&mut self) -> String {
        self.ask(RufflePlayer::list_objects).unwrap_or_default()
    }

    pub fn list_variables(&mut self) -> String {
        self.ask(RufflePlayer::list_variables).unwrap_or_default()
    }

    pub fn take_copied(&mut self) -> Option<String> {
        self.shared.state().copied.take()
    }

    pub fn take_file_request(&mut self) -> Option<FileRequest> {
        self.shared.state().files.take()
    }

    pub fn answer_file(&mut self, files: Vec<PathBuf>) {
        self.send(move |p| p.answer_file(files));
    }

    pub fn take_navigations(&mut self) -> Vec<Navigation> {
        std::mem::take(&mut self.shared.state().navigations)
    }
}

impl Drop for MoviePlayer {
    /// A script still running ends, and the thread with it. It is waited for: were the program
    /// to end while it lets go of the GPU, that would be a crash.
    fn drop(&mut self) {
        TestPlayer::stop_scripts(self);
        self.shared.closing.store(true, Ordering::Relaxed);
        self.jobs = None;
        let t = Instant::now();
        if let Some(thread) = self.thread.take() {
            while !thread.is_finished() && t.elapsed() < ANSWER {
                std::thread::sleep(Duration::from_millis(1));
            }
            if thread.is_finished() {
                let _ = thread.join();
            }
        }
    }
}

impl TestPlayer for MoviePlayer {
    fn tick(&mut self, dt: f64) {
        // (A slow movie keeps its pace: up to 1/4 s is made up for.)
        self.owed = (self.owed + dt).min(0.25);
        if self.late.is_none() {
            let dt = std::mem::take(&mut self.owed);
            self.send(move |p| p.tick(dt));
        }
    }

    fn time_to_next_tick(&self) -> f64 {
        if self.late.is_some() {
            return 0.05;
        }
        self.shared.state().next_tick
    }

    fn resize(&mut self, width: u32, height: u32, scale: f64) {
        // (A frame begins: it may have caught up.)
        if self.wait(Duration::ZERO) {
            self.send(move |p| p.resize(width, height, scale));
        }
    }

    fn render(&mut self) -> bool {
        if self.late.is_some() {
            return false;
        }
        let (watch, shared) = (self.watch, self.shared.clone());
        self.send(move |p| {
            p.render();
            if watch {
                let d = p.drawn();
                shared.state().drawn = d;
            }
        });
        self.wait(FRAME)
    }

    fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    fn input(&mut self, event: &egui::Event) {
        // Where the pointer was while a script ran doesn't matter.
        if self.late.is_some() && matches!(event, egui::Event::PointerMoved(_)) {
            return;
        }
        let event = event.clone();
        self.send(move |p| p.input(&event));
    }

    fn pointer_left(&mut self) {
        self.send(TestPlayer::pointer_left);
    }

    fn focus(&mut self, focused: bool) {
        self.send(move |p| p.focus(focused));
    }

    fn take_output(&mut self) -> String {
        let mut out = self
            .shared
            .output
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *out)
    }

    fn cursor(&self) -> egui::CursorIcon {
        if self.late.is_some() {
            return egui::CursorIcon::Progress;
        }
        self.shared.state().cursor
    }

    fn drawn(&mut self) -> Vec<Drawn> {
        if !std::mem::replace(&mut self.watch, true) {
            let d = self.ask(TestPlayer::drawn).unwrap_or_default();
            self.shared.state().drawn = d;
        }
        self.shared.state().drawn.clone()
    }

    /// How long a script has kept the movie from going on (`None`: it goes on).
    fn held(&self) -> Option<Duration> {
        (!self.ended()).then_some(self.late?.elapsed())
    }

    /// Whether the player itself failed: the movie is over.
    fn ended(&self) -> bool {
        self.shared.state().dead
    }

    /// Ends the script that runs, and from now on any that runs long.
    fn stop_scripts(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    fn text_field(&mut self) -> Option<TextField> {
        self.shared.state().text_field
    }
}
