//! SplashCraft desktop entry point.

// No console window behind the app on Windows. `splashcraft mcp` works all the same: its pipes
// are the ones it is started with. (From a command prompt, `run-jsfl` and `--check` show their
// output only when it is redirected or piped.)
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// `splashcraft --check FILE|DIR...`: open every FLA headlessly and drive all panels over it
/// (development aid; exits non-zero if any document panics or fails to open).
#[cfg(not(target_arch = "wasm32"))]
fn check(paths: &[std::path::PathBuf]) -> std::process::ExitCode {
    fn walk(p: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let skip = p
            .file_name()
            .is_some_and(|n| matches!(n.to_str(), Some("target" | ".git" | "node_modules")));
        if p.is_dir() && !skip {
            if let Ok(rd) = std::fs::read_dir(p) {
                let mut v: Vec<_> = rd.flatten().map(|e| e.path()).collect();
                v.sort();
                for c in v {
                    walk(&c, out);
                }
            }
        } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("fla")) {
            out.push(p.to_path_buf());
        }
    }
    let mut files = Vec::new();
    for p in paths {
        walk(p, &mut files);
    }
    std::panic::set_hook(Box::new(|_| {}));
    let (mut ok, mut skipped, mut panics) = (0, 0, 0);
    for f in &files {
        let Ok(bytes) = std::fs::read(f) else {
            continue;
        };
        let name = f.display().to_string();
        let t0 = std::time::Instant::now();
        eprint!("{name} … ");
        let r = std::panic::catch_unwind(|| splashcraft::App::check_document(&name, bytes));
        eprintln!("{:.1}s", t0.elapsed().as_secs_f64());
        match r {
            Ok(Ok(_)) => ok += 1,
            Ok(Err(_)) => skipped += 1,
            Err(e) => {
                panics += 1;
                let msg = e
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                    .unwrap_or_default();
                println!("PANIC {name}: {msg}");
            }
        }
    }
    println!(
        "{ok} documents checked, {skipped} not openable (binary or not FLA), {panics} panicked"
    );
    if panics > 0 {
        std::process::ExitCode::FAILURE
    } else {
        std::process::ExitCode::SUCCESS
    }
}

/// `splashcraft run-jsfl SCRIPT [--file X.fla]`: runs a JSFL script headlessly (PLAN §12a).
/// With `--file`, the document is opened first, so `fl.getDocumentDOM()` returns it.
/// `fl.trace` output goes to stdout; an uncaught error to stderr, with a failing exit.
#[cfg(not(target_arch = "wasm32"))]
fn run_jsfl(args: &[std::path::PathBuf]) -> std::process::ExitCode {
    let Some(script_path) = args.first() else {
        eprintln!("usage: splashcraft run-jsfl SCRIPT [--file X.fla]");
        return std::process::ExitCode::from(2);
    };
    let mut script = String::new();
    if let Some(i) = args.iter().position(|a| a.as_os_str() == "--file")
        && let Some(fla) = args.get(i + 1)
    {
        // (Not `canonicalize`: on Windows its paths begin with `\\?\`.)
        let abs = std::path::absolute(fla).unwrap_or_else(|_| fla.clone());
        let uri = ide_jsfl::publishing::path_to_uri(&abs.to_string_lossy()).replace('"', "\\\"");
        script.push_str(&format!("fl.openDocument(\"{uri}\");\n"));
    }
    match std::fs::read_to_string(script_path) {
        Ok(s) => script.push_str(&s),
        Err(e) => {
            eprintln!("{}: {e}", script_path.display());
            return std::process::ExitCode::FAILURE;
        }
    }
    // `fl.scriptURI`, for files beside the script.
    let abs = std::path::absolute(script_path).unwrap_or_else(|_| script_path.clone());
    let script_uri = ide_jsfl::publishing::path_to_uri(&abs.to_string_lossy());
    // (Without them texts would be measured by guess and left out of exported movies.)
    let fonts = splashcraft::fonts_native::load(&splashcraft::fonts_native::font_dirs());
    let r = ide_jsfl::run_with_fonts(
        &script,
        Box::new(ide_jsfl::LocalFilesWith(
            std::sync::Arc::new(splashcraft::script_publish_options),
            Some(script_uri),
        )),
        Some(std::sync::Arc::new(fonts)),
    );
    print!("{}", r.output);
    match r.error {
        Some(e) => {
            eprintln!("{}: {e}", script_path.display());
            std::process::ExitCode::FAILURE
        }
        None => std::process::ExitCode::SUCCESS,
    }
}

/// `splashcraft mcp [--file X.fla]`: the headless MCP server on stdin/stdout (PLAN §12).
#[cfg(not(target_arch = "wasm32"))]
fn mcp(args: &[std::path::PathBuf]) -> std::process::ExitCode {
    let fonts = splashcraft::fonts_native::load(&splashcraft::fonts_native::font_dirs());
    let mut server = ide_mcp::Server::new(Some(std::sync::Arc::new(fonts)));
    server.publish_options = Some(std::sync::Arc::new(splashcraft::script_publish_options));
    if let Some(i) = args.iter().position(|a| a.as_os_str() == "--file")
        && let Some(f) = args.get(i + 1)
        && let Err(e) = server.open(f)
    {
        eprintln!("splashcraft mcp: {e}");
        return std::process::ExitCode::FAILURE;
    }
    // On a large stack: a script's deeply nested code or data would end the server.
    let served = std::thread::Builder::new()
        .name("mcp".into())
        .stack_size(256 << 20)
        .spawn(move || server.serve(std::io::stdin().lock(), std::io::stdout().lock()))
        .map(std::thread::JoinHandle::join);
    match served {
        Ok(Ok(Ok(()))) => std::process::ExitCode::SUCCESS,
        Ok(Err(_)) => std::process::ExitCode::FAILURE,
        Ok(Ok(Err(e))) | Err(e) => {
            eprintln!("splashcraft mcp: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
const USAGE: &str = "\
Usage:
  splashcraft [FILE…]                          open documents
  splashcraft run-jsfl SCRIPT [--file X.fla]   run a JSFL script without a window
  splashcraft mcp [--file X.fla]               Model Context Protocol server on stdin/stdout
  splashcraft --check FILE|FOLDER…             open documents without a window, and report
  splashcraft --help | --version
";

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    let args: Vec<std::path::PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    if args.first().is_some_and(|a| a.as_os_str() == "--check") {
        return check(&args[1..]);
    }
    if args.first().is_some_and(|a| a.as_os_str() == "run-jsfl") {
        return run_jsfl(&args[1..]);
    }
    if args.first().is_some_and(|a| a.as_os_str() == "mcp") {
        return mcp(&args[1..]);
    }
    if let Some(a) = args.first().and_then(|a| a.to_str()) {
        match a {
            "-h" | "--help" => {
                print!("{USAGE}");
                return std::process::ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("{} {}", splashcraft::PRODUCT, env!("CARGO_PKG_VERSION"));
                return std::process::ExitCode::SUCCESS;
            }
            // (macOS's process number, given by older versions to what the Finder starts.)
            a if a.starts_with('-')
                && !a.starts_with("-psn_")
                && !std::path::Path::new(a).exists() =>
            {
                eprint!("splashcraft: unknown option {a}\n\n{USAGE}");
                return std::process::ExitCode::from(2);
            }
            _ => {}
        }
    }
    match run_app() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("splashcraft: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn run_app() -> eframe::Result {
    env_logger::init();
    splashcraft::keep_panics();
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(splashcraft::PRODUCT_TITLE)
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([800.0, 500.0])
            .with_icon(window_icon())
            // Matches packaging/linux/splashcraft.desktop (Wayland app id, X11 WM_CLASS); in a
            // Flatpak the desktop file is named after the Flatpak's id instead.
            .with_app_id(std::env::var("FLATPAK_ID").unwrap_or_else(|_| "splashcraft".into())),
        ..Default::default()
    };
    // SPLASHCRAFT_WINDOW_POS=x,y: where the window opens (desktop pixels; X11 honours it), so
    // scripted screenshots land on one monitor with one size and scale. SPLASHCRAFT_WINDOW_SIZE=w,h:
    // its size, for how dialogs fit a small one.
    let pair = |name: &str| {
        let v = std::env::var(name).ok()?;
        let (x, y) = v.split_once(',')?;
        Some([x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?])
    };
    if let Some(p) = pair("SPLASHCRAFT_WINDOW_POS") {
        options.viewport = options.viewport.with_position(p);
    }
    if let Some(s) = pair("SPLASHCRAFT_WINDOW_SIZE") {
        options.viewport = options.viewport.with_inner_size(s);
    }
    clamp_wgpu_limits(&mut options.wgpu_options);
    // eframe's own event loop, with the keys looked out for that egui doesn't report.
    let mut event_loop = winit::event_loop::EventLoop::<eframe::UserEvent>::with_user_event()
        .build()
        .map_err(eframe::Error::from)?;
    #[cfg(target_os = "macos")]
    splashcraft::opened::listen();
    let started = std::cell::Cell::new(false);
    let native = eframe::create_native(
        splashcraft::PRODUCT,
        options,
        Box::new(|cc| {
            started.set(true);
            Ok(Box::new(splashcraft::App::new(cc)))
        }),
        &event_loop,
    );
    let mut app = KeyWatch(native, Default::default());
    use winit::platform::run_on_demand::EventLoopExtRunOnDemand as _;
    event_loop.run_app_on_demand(&mut app)?;
    drop(app);
    if started.get() {
        Ok(())
    } else {
        Err(eframe::Error::AppCreation(
            "the window couldn't be opened (RUST_LOG=error says why)".into(),
        ))
    }
}

/// eframe's application, each press of Caps Lock and of Ctrl+V told to SplashCraft (egui
/// reports Ctrl+V only with text on the clipboard); the modifier keys held.
#[cfg(not(target_arch = "wasm32"))]
struct KeyWatch<'a>(
    eframe::EframeWinitApplication<'a>,
    winit::keyboard::ModifiersState,
);

#[cfg(not(target_arch = "wasm32"))]
impl winit::application::ApplicationHandler<eframe::UserEvent> for KeyWatch<'_> {
    fn resumed(&mut self, el: &winit::event_loop::ActiveEventLoop) {
        self.0.resumed(el);
    }

    fn window_event(
        &mut self,
        el: &winit::event_loop::ActiveEventLoop,
        id: winit::window::WindowId,
        event: winit::event::WindowEvent,
    ) {
        use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};
        if let winit::event::WindowEvent::ModifiersChanged(m) = &event {
            self.1 = m.state();
        }
        if let winit::event::WindowEvent::KeyboardInput { event: k, .. } = &event
            && k.state.is_pressed()
            && !k.repeat
        {
            let cmd = if cfg!(target_os = "macos") {
                self.1.super_key()
            } else {
                self.1.control_key()
            };
            // V, or its key on a layout without Latin letters.
            let v = match &k.logical_key {
                Key::Character(c) if c.is_ascii() => c.eq_ignore_ascii_case("v"),
                Key::Character(_) => k.physical_key == PhysicalKey::Code(KeyCode::KeyV),
                _ => false,
            };
            if (cmd && v) || k.logical_key == Key::Named(NamedKey::Paste) {
                splashcraft::paste_pressed();
            }
        }
        if let winit::event::WindowEvent::KeyboardInput { event: k, .. } = &event
            && k.state.is_pressed()
            && !k.repeat
            && k.logical_key == Key::Named(NamedKey::CapsLock)
        {
            splashcraft::caps_lock_pressed();
        }
        self.0.window_event(el, id, event);
    }

    fn new_events(
        &mut self,
        el: &winit::event_loop::ActiveEventLoop,
        cause: winit::event::StartCause,
    ) {
        self.0.new_events(el, cause);
    }

    fn user_event(&mut self, el: &winit::event_loop::ActiveEventLoop, event: eframe::UserEvent) {
        self.0.user_event(el, event);
    }

    fn device_event(
        &mut self,
        el: &winit::event_loop::ActiveEventLoop,
        id: winit::event::DeviceId,
        event: winit::event::DeviceEvent,
    ) {
        self.0.device_event(el, id, event);
    }

    fn about_to_wait(&mut self, el: &winit::event_loop::ActiveEventLoop) {
        self.0.about_to_wait(el);
    }

    fn suspended(&mut self, el: &winit::event_loop::ActiveEventLoop) {
        self.0.suspended(el);
    }

    fn exiting(&mut self, el: &winit::event_loop::ActiveEventLoop) {
        self.0.exiting(el);
    }

    fn memory_warning(&mut self, el: &winit::event_loop::ActiveEventLoop) {
        self.0.memory_warning(el);
    }
}

/// egui asks for wgpu's default limits, which some GPUs fall just short of: the Raspberry
/// Pi 5's V3D Vulkan driver has 15 inter-stage shader variables where the defaults want 16,
/// and device creation then fails. Lower each requested limit to what the adapter offers.
#[cfg(not(target_arch = "wasm32"))]
fn clamp_wgpu_limits(config: &mut eframe::egui_wgpu::WgpuConfiguration) {
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(create) = &mut config.wgpu_setup {
        let egui_descriptor = std::sync::Arc::clone(&create.device_descriptor);
        create.device_descriptor = std::sync::Arc::new(move |adapter| {
            let mut descriptor = egui_descriptor(adapter);
            descriptor.required_limits = descriptor
                .required_limits
                .or_worse_values_from(&adapter.limits());
            descriptor
        });
    }
}

/// The window (and, unbundled on macOS, Dock) icon; packaging/ holds the release icons.
#[cfg(not(target_arch = "wasm32"))]
fn window_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
        .expect("embedded icon.png decodes")
}

#[cfg(target_arch = "wasm32")]
fn main() {}
