//! Conversion des touches winit -> Ruffle.
//! Si une variante n'existe pas dans ta version de Ruffle, le compilateur
//! l'indiquera : retire-la simplement de la liste.

use ruffle_core::events::{KeyDescriptor, KeyLocation, LogicalKey, NamedKey, PhysicalKey};
use winit::event::KeyEvent;
use winit::keyboard::{Key, KeyCode, KeyLocation as WLoc, NamedKey as WNamed, PhysicalKey as WPhys};

macro_rules! map_physical {
    ($code:expr; $($k:ident),* $(,)?) => {
        match $code {
            $(KeyCode::$k => PhysicalKey::$k,)*
            _ => PhysicalKey::Unknown,
        }
    };
}

macro_rules! map_named {
    ($key:expr; $($k:ident),* $(,)?) => {
        match $key {
            $(WNamed::$k => LogicalKey::Named(NamedKey::$k),)*
            WNamed::Space => LogicalKey::Character(' '),
            _ => LogicalKey::Unknown,
        }
    };
}

pub fn to_ruffle(ev: &KeyEvent) -> KeyDescriptor {
    let physical_key = match ev.physical_key {
        WPhys::Code(c) => map_physical!(c;
            ArrowLeft, ArrowRight, ArrowUp, ArrowDown,
            Space, Enter, Escape, Tab, Backspace,
            ShiftLeft, ShiftRight, ControlLeft, ControlRight, AltLeft, AltRight,
            Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
            KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM,
            KeyN, KeyO, KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
        ),
        _ => PhysicalKey::Unknown,
    };

    let logical_key = match &ev.logical_key {
        Key::Character(s) => s
            .chars()
            .next()
            .map(LogicalKey::Character)
            .unwrap_or(LogicalKey::Unknown),
        Key::Named(n) => map_named!(n;
            ArrowLeft, ArrowRight, ArrowUp, ArrowDown,
            Enter, Escape, Tab, Backspace, Shift, Control, Alt,
        ),
        _ => LogicalKey::Unknown,
    };

    let key_location = match ev.location {
        WLoc::Left => KeyLocation::Left,
        WLoc::Right => KeyLocation::Right,
        WLoc::Numpad => KeyLocation::Numpad,
        _ => KeyLocation::Standard,
    };

    KeyDescriptor { physical_key, logical_key, key_location }
}
