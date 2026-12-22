//! egui keys as Ruffle's key events.

use ruffle_core::events::{
    KeyDescriptor, KeyLocation, LogicalKey, NamedKey, PhysicalKey, TextControlCode,
};

/// The key descriptor of an egui key (`None` for keys the SWF player has no code for).
pub(crate) fn descriptor(key: egui::Key, shift: bool) -> Option<KeyDescriptor> {
    use egui::Key as K;
    let (physical, logical) = match key {
        K::ArrowDown => (PhysicalKey::ArrowDown, named(NamedKey::ArrowDown)),
        K::ArrowLeft => (PhysicalKey::ArrowLeft, named(NamedKey::ArrowLeft)),
        K::ArrowRight => (PhysicalKey::ArrowRight, named(NamedKey::ArrowRight)),
        K::ArrowUp => (PhysicalKey::ArrowUp, named(NamedKey::ArrowUp)),
        K::Escape => (PhysicalKey::Escape, named(NamedKey::Escape)),
        K::Tab => (PhysicalKey::Tab, named(NamedKey::Tab)),
        K::Backspace => (PhysicalKey::Backspace, named(NamedKey::Backspace)),
        K::Enter => (PhysicalKey::Enter, named(NamedKey::Enter)),
        K::Space => (PhysicalKey::Space, LogicalKey::Character(' ')),
        K::Insert => (PhysicalKey::Insert, named(NamedKey::Insert)),
        K::Delete => (PhysicalKey::Delete, named(NamedKey::Delete)),
        K::Home => (PhysicalKey::Home, named(NamedKey::Home)),
        K::End => (PhysicalKey::End, named(NamedKey::End)),
        K::PageUp => (PhysicalKey::PageUp, named(NamedKey::PageUp)),
        K::PageDown => (PhysicalKey::PageDown, named(NamedKey::PageDown)),
        K::Comma => (PhysicalKey::Comma, ch(shift, ',', '<')),
        K::Period => (PhysicalKey::Period, ch(shift, '.', '>')),
        K::Slash => (PhysicalKey::Slash, ch(shift, '/', '?')),
        K::Questionmark => (PhysicalKey::Slash, LogicalKey::Character('?')),
        K::Backslash => (PhysicalKey::Backslash, ch(shift, '\\', '|')),
        K::Pipe => (PhysicalKey::Backslash, LogicalKey::Character('|')),
        K::OpenBracket => (PhysicalKey::BracketLeft, ch(shift, '[', '{')),
        K::OpenCurlyBracket => (PhysicalKey::BracketLeft, LogicalKey::Character('{')),
        K::CloseBracket => (PhysicalKey::BracketRight, ch(shift, ']', '}')),
        K::CloseCurlyBracket => (PhysicalKey::BracketRight, LogicalKey::Character('}')),
        K::Backtick => (PhysicalKey::Backquote, ch(shift, '`', '~')),
        K::Minus => (PhysicalKey::Minus, ch(shift, '-', '_')),
        K::Equals => (PhysicalKey::Equal, ch(shift, '=', '+')),
        K::Plus => (PhysicalKey::Equal, LogicalKey::Character('+')),
        K::Semicolon => (PhysicalKey::Semicolon, ch(shift, ';', ':')),
        K::Colon => (PhysicalKey::Semicolon, LogicalKey::Character(':')),
        K::Quote => (PhysicalKey::Quote, ch(shift, '\'', '"')),
        K::Exclamationmark => (PhysicalKey::Digit1, LogicalKey::Character('!')),
        K::IntlBackslash => (PhysicalKey::IntlBackslash, ch(shift, '\\', '|')),
        K::Num0 => (PhysicalKey::Digit0, ch(shift, '0', ')')),
        K::Num1 => (PhysicalKey::Digit1, ch(shift, '1', '!')),
        K::Num2 => (PhysicalKey::Digit2, ch(shift, '2', '@')),
        K::Num3 => (PhysicalKey::Digit3, ch(shift, '3', '#')),
        K::Num4 => (PhysicalKey::Digit4, ch(shift, '4', '$')),
        K::Num5 => (PhysicalKey::Digit5, ch(shift, '5', '%')),
        K::Num6 => (PhysicalKey::Digit6, ch(shift, '6', '^')),
        K::Num7 => (PhysicalKey::Digit7, ch(shift, '7', '&')),
        K::Num8 => (PhysicalKey::Digit8, ch(shift, '8', '*')),
        K::Num9 => (PhysicalKey::Digit9, ch(shift, '9', '(')),
        K::Copy => (PhysicalKey::Unknown, named(NamedKey::Copy)),
        K::Cut => (PhysicalKey::Unknown, named(NamedKey::Cut)),
        K::Paste => (PhysicalKey::Unknown, named(NamedKey::Paste)),
        // Modifiers come from `egui::Modifiers` (see `modifier`).
        K::ShiftLeft
        | K::ShiftRight
        | K::ControlLeft
        | K::ControlRight
        | K::AltLeft
        | K::AltRight
        | K::SuperLeft
        | K::SuperRight
        | K::BrowserBack => return None,
        k => {
            let name = k.name();
            if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()) {
                (function(n)?, named(function_named(n)?))
            } else {
                let c = name.chars().next().filter(|c| c.is_ascii_uppercase())?;
                let lower = c.to_ascii_lowercase();
                (letter(c)?, ch(shift, lower, c))
            }
        }
    };
    Some(KeyDescriptor {
        physical_key: physical,
        logical_key: logical,
        key_location: KeyLocation::Standard,
    })
}

/// The key descriptor of a modifier key: 0 Shift, 1 Control, 2 Alt.
pub(crate) fn modifier(which: usize) -> KeyDescriptor {
    let (physical, logical) = match which {
        0 => (PhysicalKey::ShiftLeft, NamedKey::Shift),
        1 => (PhysicalKey::ControlLeft, NamedKey::Control),
        _ => (PhysicalKey::AltLeft, NamedKey::Alt),
    };
    KeyDescriptor {
        physical_key: physical,
        logical_key: named(logical),
        key_location: KeyLocation::Left,
    }
}

/// The text-editing action of a key press, as Ruffle's desktop player maps them.
pub(crate) fn text_control(key: egui::Key, m: egui::Modifiers) -> Option<TextControlCode> {
    use TextControlCode as T;
    use egui::Key as K;
    let cmd = m.command;
    let shift = m.shift;
    Some(match key {
        K::Enter => T::Enter,
        K::A if cmd => T::SelectAll,
        K::C if cmd => T::Copy,
        K::V if cmd => T::Paste,
        K::X if cmd => T::Cut,
        K::Copy => T::Copy,
        K::Paste => T::Paste,
        K::Cut => T::Cut,
        K::Backspace if cmd => T::BackspaceWord,
        K::Backspace => T::Backspace,
        K::Delete if cmd => T::DeleteWord,
        K::Delete => T::Delete,
        K::ArrowLeft if cmd && shift => T::SelectLeftWord,
        K::ArrowLeft if cmd => T::MoveLeftWord,
        K::ArrowLeft if shift => T::SelectLeft,
        K::ArrowLeft => T::MoveLeft,
        K::ArrowRight if cmd && shift => T::SelectRightWord,
        K::ArrowRight if cmd => T::MoveRightWord,
        K::ArrowRight if shift => T::SelectRight,
        K::ArrowRight => T::MoveRight,
        K::Home if cmd && shift => T::SelectLeftDocument,
        K::Home if cmd => T::MoveLeftDocument,
        K::Home if shift => T::SelectLeftLine,
        K::Home => T::MoveLeftLine,
        K::End if cmd && shift => T::SelectRightDocument,
        K::End if cmd => T::MoveRightDocument,
        K::End if shift => T::SelectRightLine,
        K::End => T::MoveRightLine,
        _ => return None,
    })
}

fn named(k: NamedKey) -> LogicalKey {
    LogicalKey::Named(k)
}

fn ch(shift: bool, plain: char, shifted: char) -> LogicalKey {
    LogicalKey::Character(if shift { shifted } else { plain })
}

fn letter(c: char) -> Option<PhysicalKey> {
    use PhysicalKey as P;
    const KEYS: [PhysicalKey; 26] = [
        P::KeyA,
        P::KeyB,
        P::KeyC,
        P::KeyD,
        P::KeyE,
        P::KeyF,
        P::KeyG,
        P::KeyH,
        P::KeyI,
        P::KeyJ,
        P::KeyK,
        P::KeyL,
        P::KeyM,
        P::KeyN,
        P::KeyO,
        P::KeyP,
        P::KeyQ,
        P::KeyR,
        P::KeyS,
        P::KeyT,
        P::KeyU,
        P::KeyV,
        P::KeyW,
        P::KeyX,
        P::KeyY,
        P::KeyZ,
    ];
    KEYS.get((c as u8).checked_sub(b'A')? as usize).copied()
}

fn function(n: u8) -> Option<PhysicalKey> {
    use PhysicalKey as P;
    const KEYS: [PhysicalKey; 12] = [
        P::F1,
        P::F2,
        P::F3,
        P::F4,
        P::F5,
        P::F6,
        P::F7,
        P::F8,
        P::F9,
        P::F10,
        P::F11,
        P::F12,
    ];
    KEYS.get(n.checked_sub(1)? as usize).copied()
}

fn function_named(n: u8) -> Option<NamedKey> {
    use NamedKey as N;
    const KEYS: [NamedKey; 12] = [
        N::F1,
        N::F2,
        N::F3,
        N::F4,
        N::F5,
        N::F6,
        N::F7,
        N::F8,
        N::F9,
        N::F10,
        N::F11,
        N::F12,
    ];
    KEYS.get(n.checked_sub(1)? as usize).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_digits_and_function_keys() {
        let a = descriptor(egui::Key::A, false).unwrap();
        assert_eq!(a.physical_key, PhysicalKey::KeyA);
        assert!(matches!(a.logical_key, LogicalKey::Character('a')));
        let z = descriptor(egui::Key::Z, true).unwrap();
        assert_eq!(z.physical_key, PhysicalKey::KeyZ);
        assert!(matches!(z.logical_key, LogicalKey::Character('Z')));
        let f12 = descriptor(egui::Key::F12, false).unwrap();
        assert_eq!(f12.physical_key, PhysicalKey::F12);
        assert!(descriptor(egui::Key::F13, false).is_none());
        let five = descriptor(egui::Key::Num5, true).unwrap();
        assert!(matches!(five.logical_key, LogicalKey::Character('%')));
        assert!(descriptor(egui::Key::ShiftLeft, false).is_none());
    }
}
