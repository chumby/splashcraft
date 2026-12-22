//! Legacy 5.5's warnings that Preferences ▸ Warnings turns off: their texts, buttons and what goes
//! on after them.
//!
//! Panels and the stage only see the [`Session`](crate::session::Session), so they leave a
//! [`Pending`] in `Session::warning`; the app asks it (or, with the warning off, goes on as
//! OK / Yes would).

use crate::prefs;

/// The buttons under a warning (OK, or Yes, on the right).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Buttons {
    Ok,
    CancelOk,
    NoYes,
    /// Save over the only original: Enter is Cancel.
    CancelSave,
}

/// What follows the warning: `yes` is OK / Yes (also when the warning is off), else Cancel /
/// No.
#[derive(Debug, Clone, PartialEq)]
pub enum Then {
    /// Nothing more.
    Nothing,
    /// Insert ▸ Motion Tween after converting the selection to a symbol.
    ConvertAndTween,
    /// Insert ▸ Motion Tween with the selected objects' scripts (OK only).
    MotionTween,
    /// Properties' instance behaviour menu: the instance at `path` becomes `behavior`.
    InstanceBehavior {
        path: ide_command::ElementPath,
        behavior: String,
    },
    /// A library item dropped on the stage at `at`: onto a motion tween span (it becomes the
    /// tween's target), or an embedded video onto a span too short for it (Yes lengthens
    /// the span).
    Drop { name: String, at: (f64, f64) },
    /// Edit ▸ Paste onto a motion tween's target (the session keeps what is pasted).
    Paste,
    /// File ▸ Save of document `0` (`Session::id`), whose file would lose something.
    Save(u64),
    /// The Actions panel's Export Script with the text to write.
    Export(String),
    /// Double-click on a primitive (element `er` of the level edited): it becomes a drawing
    /// object, opened for editing.
    EditPrimitive(ide_render::ElementRef),
    /// Leaving a drawing object holding more than shapes (editing level `level`): it stays
    /// a group, then `leave` goes on.
    KeepGroup {
        level: usize,
        leave: crate::session::Leave,
    },
}

/// A warning waiting to be asked.
#[derive(Debug, Clone, PartialEq)]
pub struct Pending {
    /// Its index in [`prefs::WARNINGS`].
    pub which: usize,
    pub text: String,
    pub then: Then,
}

impl Pending {
    pub fn new(which: usize, then: Then) -> Self {
        Self {
            which,
            text: text(which).to_owned(),
            then,
        }
    }

    pub fn buttons(&self) -> Buttons {
        buttons(self.which)
    }
}

/// The warning being asked, with its "Don't show again." box.
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub pending: Pending,
    pub dont: bool,
}

/// Warning `which`'s buttons, as legacy 5.5 shows them.
pub fn buttons(which: usize) -> Buttons {
    match which {
        prefs::WARN_MOTION_FRAME_SCRIPT
        | prefs::WARN_MOTION_TARGET_SCRIPT
        | prefs::WARN_IK_BONES
        | prefs::WARN_RSL_PRELOAD => Buttons::Ok,
        prefs::WARN_INSERT_FRAMES => Buttons::NoYes,
        prefs::WARN_OLD_FORMAT | prefs::WARN_LEFT_OUT | prefs::WARN_CHANGED => Buttons::CancelSave,
        _ => Buttons::CancelOk,
    }
}

/// Warning `which`'s text (legacy 5.5's own, its slips kept).
pub fn text(which: usize) -> &'static str {
    match which {
        prefs::WARN_CLASS => {
            "A definition for the document class could not be found in the classpath, so one \
             will be automatically generated in the SWF file upon export."
        }
        prefs::WARN_TWEEN_MULTIPLE => {
            "Multiple objects are selected. You must convert them to a symbol in order to \
             tween them. Do you want to convert them and create a tween?"
        }
        prefs::WARN_TWEEN_CONVERT => {
            "The selected item cannot be tweened. You must convert this to a symbol in order \
             to tween. Do you want to convert and create a tween?"
        }
        prefs::WARN_ENCODING => {
            "The selected encoding does not have all of the characters of the current \
             encoding. This may result in question marks ('?') or random characters. Do you \
             want to continue with the export?"
        }
        prefs::WARN_SYMBOL_CONVERSION => {
            "Converting this symbol deletes current ActionScript.  Do you want to continue?"
        }
        prefs::WARN_REPLACE_TARGET => "Do you wish to replace the existing tween target object?",
        prefs::WARN_DRAWING_TO_GROUP => {
            "Drawing Objects can only contain shapes. This object will be automatically \
             converted to a Group."
        }
        prefs::WARN_TO_DRAWING_OBJECT => {
            "To edit this object, SplashCraft must convert it to a drawing object"
        }
        prefs::WARN_MOTION_FRAME_SCRIPT => {
            "The motion tween cannot be created because ActionScript exists on the selected \
             frame. Please remove the frame script before creating the motion tween."
        }
        prefs::WARN_MOTION_TARGET_SCRIPT => {
            "One or more of the selected objects contains contains ActionScript. This script \
             will apply for the entire span."
        }
        prefs::WARN_IK_BONES => {
            "Inverse kinematics bones do not support this version of ActionScript. To see the \
             bones on your objects you must target at least ActionScript 3.0"
        }
        _ => "",
    }
}

/// Save over a file that holds more than the document, is of an older format, or was `changed` by
/// another program: the warning and its text (the older format's first paragraphs legacy 5.5's; it
/// says nothing of a changed file). `None`: nothing is lost.
pub fn save_over(lossy: Option<&crate::session::Lossy>, changed: bool) -> Option<(usize, String)> {
    if lossy.is_none() && !changed {
        return None;
    }
    let none = crate::session::Lossy::default();
    let lossy = lossy.unwrap_or(&none);
    let mut t = String::new();
    if changed {
        t.push_str(
            "Another program has changed this file since it was opened or saved here. Saving \
             replaces those changes.\n\n",
        );
    }
    if lossy.converted {
        t.push_str(
            "This file will be converted from an older format to the 5.5 format. You will not be \
             able to open it in a previous version.\n\n",
        );
    }
    let n = lossy.left_out.len();
    if n > 0 {
        t.push_str("These parts of it couldn't be read, and will be gone from the file:\n");
        for x in lossy.left_out.iter().take(8) {
            t.push_str(&format!("• {x}\n"));
        }
        if n > 8 {
            t.push_str(&format!("and {} more\n", n - 8));
        }
        t.push('\n');
    }
    t.push_str(if changed {
        "To keep both, choose the 'Save As…' command."
    } else {
        "To keep the original file, choose the 'Save As…' command."
    });
    let which = if changed {
        prefs::WARN_CHANGED
    } else if n > 0 {
        prefs::WARN_LEFT_OUT
    } else {
        prefs::WARN_OLD_FORMAT
    };
    Some((which, t))
}

/// Insert frames when importing content: an embedded video needing `frames` frames.
pub fn insert_frames_text(frames: u32) -> String {
    format!(
        "This video requires {frames} frames to display its entire length. The selected \
         timeline span is not long enough. Do you want the required number of frames \
         automatically inserted into the timeline span?"
    )
}

/// Compiled clips defining classes for symbols: compiled clip `clip` defines `class`, which
/// a symbol's linkage names.
pub fn compiled_clip_text(clip: &str, class: &str) -> String {
    format!(
        "This symbol won't support frame scripts because the compiled clip '{clip}' contains \
         a definition for {class}. To override the {class} definition, place a custom class \
         file within your classpath."
    )
}

/// The Output panel's line for text needing embedded fonts (legacy 5.5's movie builder).
pub const EMBED_FONTS: &str = "Fonts should be embedded for any text that may be edited at \
runtime, other than text with the \"Use Device Fonts\" setting. Use the Text > Font Embedding \
command to embed fonts.";

/// Whether the document has input text drawn in a font it doesn't embed (no font item for the face,
/// not device fonts): legacy 5.5's movie builder then writes [`EMBED_FONTS`] (dynamic text
/// doesn't).
pub fn needs_embedded_fonts(doc: &ide_model::Document) -> bool {
    use ide_model::PageElement;
    fn needs(doc: &ide_model::Document, e: &PageElement) -> bool {
        match e {
            PageElement::Text(t) => {
                t.kind == "DOMInputText"
                    && t.font_rendering_mode.as_deref() != Some("device")
                    && t.text_runs.iter().flat_map(|l| l.iter()).any(|r| {
                        let face = r
                            .text_attrs
                            .as_ref()
                            .and_then(|w| w.get())
                            .and_then(|a| a.face.clone())
                            .unwrap_or_default();
                        !doc.dom.fonts.iter().flat_map(|l| l.iter()).any(|f| {
                            f.font.as_deref() == Some(face.as_str())
                                || f.name
                                    .as_deref()
                                    .is_some_and(|n| face == n || face.strip_suffix('*') == Some(n))
                        })
                    })
            }
            PageElement::Group(g) => g
                .members
                .iter()
                .flat_map(|l| l.iter())
                .any(|e| needs(doc, e)),
            _ => false,
        }
    }
    let symbols = doc
        .symbols
        .values()
        .flat_map(|f| f.item.timeline.iter().flat_map(|l| l.iter()));
    doc.scenes()
        .chain(symbols)
        .flat_map(|t| t.layers.iter().flat_map(|l| l.iter()))
        .flat_map(|l| l.frames.iter().flat_map(|f| f.iter()))
        .flat_map(|f| f.elements.iter().flat_map(|e| e.iter()))
        .any(|e| needs(doc, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_given_warning_has_its_text() {
        for (i, (label, given)) in prefs::WARNINGS.iter().enumerate() {
            let special = [
                prefs::WARN_OLD_FORMAT,
                prefs::WARN_INSERT_FRAMES,
                prefs::WARN_COMPILED_CLIP,
                prefs::WARN_EMBED_FONT,
                prefs::WARN_TEMPLATE_HISTORY,
                prefs::WARN_RECOVERY,
                prefs::WARN_RSL_PRELOAD,
                prefs::WARN_FEATURES,
            ];
            if *given && !special.contains(&i) {
                assert!(!text(i).is_empty(), "{label}");
            }
        }
        assert!(insert_frames_text(497).starts_with("This video requires 497 frames"));
    }
}
