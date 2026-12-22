//! `fl.addEventListener`'s listeners. They outlive their script, as in legacy 5.5: its
//! [`crate::Engine`] is kept by the host while it has any, and the host says what happens in the
//! application ([`crate::Engine::fire`]). Their ids count up over the program's life, and a script
//! can remove another's by id.

use std::sync::Mutex;

use boa_engine::{Context, JsResult, JsValue};

use crate::{arg_string, with_state};

/// What [`crate::Engine::fire`] takes and `fl.addEventListener` listens to.
pub const DOCUMENT_NEW: &str = "documentNew";
pub const DOCUMENT_OPENED: &str = "documentOpened";
pub const DOCUMENT_CLOSED: &str = "documentClosed";
pub const DOCUMENT_CHANGED: &str = "documentChanged";
pub const LAYER_CHANGED: &str = "layerChanged";
pub const FRAME_CHANGED: &str = "frameChanged";
pub const MOUSE_MOVE: &str = "mouseMove";

struct Listeners {
    engines: u64,
    ids: u32,
    /// Engine, id and event.
    live: Vec<(u64, u32, String)>,
}

static LISTENERS: Mutex<Listeners> = Mutex::new(Listeners {
    engines: 0,
    ids: 0,
    live: Vec::new(),
});

fn with<T>(f: impl FnOnce(&mut Listeners) -> T) -> T {
    f(&mut LISTENERS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// A number for a new engine.
pub(crate) fn engine() -> u64 {
    with(|l| {
        l.engines += 1;
        l.engines
    })
}

/// The engine is gone, and its listeners with it.
pub(crate) fn forget(engine: u64) {
    with(|l| l.live.retain(|x| x.0 != engine));
}

/// Whether engine `engine` has a listener of `event` (`None`: of any).
pub fn listens(engine: u64, event: Option<&str>) -> bool {
    with(|l| (l.live.iter()).any(|(e, _, t)| *e == engine && event.is_none_or(|w| w == t)))
}

/// `__listen(event)`: a new listener's id.
pub(crate) fn host_listen(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let event = arg_string(args, 0, ctx)?;
    let engine = with_state(|s| s.engine).unwrap_or(0);
    Ok(JsValue::from(with(|l| {
        l.ids += 1;
        l.live.push((engine, l.ids, event));
        l.ids
    })))
}

/// `__unlisten(event, id)`: whether there was one, of any script.
pub(crate) fn host_unlisten(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let event = arg_string(args, 0, ctx)?;
    let id = args.get(1).map_or(Ok(0.0), |v| v.to_number(ctx))?;
    Ok(JsValue::from(with(|l| {
        let n = l.live.len();
        (l.live).retain(|(_, i, t)| f64::from(*i) != id || *t != event);
        l.live.len() < n
    })))
}

/// `__listening(id)`: whether the listener is still there.
pub(crate) fn host_listening(
    _: &JsValue,
    args: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let id = args.first().map_or(Ok(0.0), |v| v.to_number(ctx))?;
    Ok(JsValue::from(with(|l| {
        l.live.iter().any(|x| f64::from(x.1) == id)
    })))
}
