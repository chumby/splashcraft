//! Document data that changes without a History step, as in legacy 5.5: Publish Settings, SWF
//! HISTORY, File Info, Grid and Snapping settings, ruler guides and the Auto-Save marks. Where Undo
//! puts a whole document back, what changed of it since stays.

use crate::{Command, ViewSettings, apply, swf_history};
use ide_model::{Document, TimelineRef, xmp};

/// Stores `packet` as the document's XMP packet (`None`: it has none).
pub fn set_xmp(doc: &mut Document, packet: Option<Vec<u8>>) {
    let x = &mut doc.other;
    let Some(packet) = packet else {
        x.files.remove(xmp::PATH);
        x.order.retain(|o| o != xmp::PATH);
        return;
    };
    if !x.order.iter().any(|o| o == xmp::PATH) {
        let at = x
            .order
            .iter()
            .position(|o| o == "DOMDocument.xml")
            .map_or(x.order.len(), |i| i + 1);
        x.order.insert(at, xmp::PATH.into());
        if !x.order.iter().any(|o| o == "META-INF/") {
            x.order.insert(at.min(x.order.len()), "META-INF/".into());
        }
    }
    x.files.insert(xmp::PATH.into(), packet.into());
}

/// `doc` takes the place of `now`, which was `was` before it changed without steps: those
/// changes are made to `doc` too. Whether there were any.
pub fn keep(was: &Document, now: &Document, doc: &mut Document) -> bool {
    let mut any = false;
    if now.publish_settings != was.publish_settings {
        doc.publish_settings = now.publish_settings.clone();
        any = true;
    }
    let published = swf_history::entries(now);
    if published != swf_history::entries(was) {
        swf_history::set(doc, &published);
        any = true;
    }
    let packet = now.other.get(xmp::PATH);
    if packet != was.other.get(xmp::PATH) {
        set_xmp(doc, packet.map(<[u8]>::to_vec));
        any = true;
    }
    let view = ViewSettings::of(now);
    if view != ViewSettings::of(was) {
        let _ = apply(doc, &Command::SetView(view));
        any = true;
    }
    let (n, w) = (&now.dom, &was.dom);
    if n.auto_save_enabled != w.auto_save_enabled {
        doc.dom.auto_save_enabled = n.auto_save_enabled;
        any = true;
    }
    if n.auto_save_has_prompted != w.auto_save_has_prompted {
        doc.dom.auto_save_has_prompted = n.auto_save_has_prompted;
        any = true;
    }
    let scenes = (0..now.scenes().count()).map(TimelineRef::Scene);
    let symbols =
        (now.symbols.values()).filter_map(|s| s.item.name.clone().map(TimelineRef::Symbol));
    for t in scenes.chain(symbols) {
        let (Some(a), Some(b)) = (was.timeline(&t), now.timeline(&t)) else {
            continue;
        };
        if a.guides != b.guides
            && let Some(tl) = doc.timeline_mut(&t)
        {
            tl.guides = b.guides.clone();
            any = true;
        }
    }
    any
}

/// The document `cmd` put in the place of the whole one, if it did.
pub(crate) fn whole(cmd: &Command) -> Option<&Document> {
    match cmd {
        Command::ReplaceDocument(d) => Some(&d.0),
        Command::Batch(list) => list.iter().rev().find_map(whole),
        _ => None,
    }
}
