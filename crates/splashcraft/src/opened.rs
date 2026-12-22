//! What the system asks of SplashCraft while it runs: on macOS to open files (a double-click
//! in the Finder, Open With, a file dropped on the Dock icon), and to quit (⌘Q, Quit in the
//! application's menu or the Dock's, logging out). Elsewhere files are named on the command line
//! and quitting closes the window.

use std::path::PathBuf;
use std::sync::Mutex;

static OPENED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static QUIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static WAKE: Mutex<Option<egui::Context>> = Mutex::new(None);

/// `paths` are to be opened, at the next frame that can.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn add(paths: impl IntoIterator<Item = PathBuf>) {
    if let Ok(mut o) = OPENED.lock() {
        o.extend(paths);
    }
    repaint();
}

/// Draws the window again; false when there is none.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn repaint() -> bool {
    let wake = WAKE.lock().ok().and_then(|w| w.clone());
    if let Some(ctx) = &wake {
        ctx.request_repaint();
    }
    wake.is_some()
}

/// The program is to quit. False when it can do so at once; else it asks about unsaved
/// documents at the next frame, and ends by itself.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn quit() -> bool {
    let asks = repaint();
    QUIT.store(asks, std::sync::atomic::Ordering::Relaxed);
    asks
}

/// Whether it was to quit since the last call, asked by the window of `ctx`.
pub(crate) fn take_quit(ctx: &egui::Context) -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    QUIT.load(Relaxed)
        && (WAKE.lock()).is_ok_and(|w| w.as_ref() == Some(ctx))
        && QUIT.swap(false, Relaxed)
}

/// The files asked for since the last call.
pub(crate) fn take() -> Vec<PathBuf> {
    OPENED
        .lock()
        .map(|mut o| std::mem::take(&mut *o))
        .unwrap_or_default()
}

/// The window to wake when a file comes.
pub(crate) fn wake(ctx: &egui::Context) {
    if let Ok(mut w) = WAKE.lock() {
        *w = Some(ctx.clone());
    }
}

/// Listens for them, once the event loop is made and before it runs. winit has an
/// application delegate of its own and stops when it finds another in its place, so the methods
/// are added to that one.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn listen() {
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    use objc2::{MainThreadMarker, sel};
    use objc2_app_kit::NSApplication;
    use objc2_foundation::{NSArray, NSURL};

    extern "C-unwind" fn open_urls(
        _this: &AnyObject,
        _cmd: Sel,
        _app: &AnyObject,
        urls: &NSArray<NSURL>,
    ) {
        add((urls.iter())
            .filter(|u| u.isFileURL())
            .filter_map(|u| Some(PathBuf::from(u.path()?.to_string()))));
    }

    // `NSApplicationTerminateReply`: 0 cancels, 1 quits now.
    extern "C-unwind" fn should_terminate(_this: &AnyObject, _cmd: Sel, _app: &AnyObject) -> usize {
        usize::from(!quit())
    }

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    let Some(delegate) = app.delegate() else {
        return;
    };
    let object: &AnyObject = (*delegate).as_ref();
    let class: *const AnyClass = object.class();
    let imp = open_urls as extern "C-unwind" fn(&AnyObject, Sel, &AnyObject, &NSArray<NSURL>);
    // SAFETY: the function has the arguments `application:openURLs:` is called with (an object,
    // the selector, two objects) and returns nothing, as the type string says; adding a method
    // to a class in use is allowed, and this runs on the main thread before any event.
    unsafe {
        let imp: Imp = std::mem::transmute(imp);
        objc2::ffi::class_addMethod(
            class.cast_mut(),
            sel!(application:openURLs:),
            imp,
            c"v@:@@".as_ptr(),
        );
    }
    let imp = should_terminate as extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> usize;
    // SAFETY: as above, for `applicationShouldTerminate:`, which has one object and returns an
    // `NSUInteger`.
    unsafe {
        let imp: Imp = std::mem::transmute(imp);
        objc2::ffi::class_addMethod(
            class.cast_mut(),
            sel!(applicationShouldTerminate:),
            imp,
            c"Q@:@".as_ptr(),
        );
    }
    // AppKit asks a delegate what it answers to when it is set.
    app.setDelegate(None);
    app.setDelegate(Some(&delegate));
}

/// Takes ⌥⌘H from Hide Others in the application's menu (winit's): it is View ▸ Show Shape
/// Hints. The menu item stays.
#[cfg(target_os = "macos")]
pub(crate) fn free_shape_hints_key() {
    use objc2_app_kit::{NSApplication, NSEventModifierFlags};
    let Some(mtm) = objc2::MainThreadMarker::new() else {
        return;
    };
    let Some(bar) = NSApplication::sharedApplication(mtm).mainMenu() else {
        return;
    };
    for item in bar.itemArray().iter().filter_map(|i| i.submenu()) {
        for i in item.itemArray().iter() {
            let m = i.keyEquivalentModifierMask();
            if i.keyEquivalent().to_string() == "h" && m.contains(NSEventModifierFlags::Option) {
                i.setKeyEquivalent(&objc2_foundation::NSString::new());
            }
        }
    }
}
