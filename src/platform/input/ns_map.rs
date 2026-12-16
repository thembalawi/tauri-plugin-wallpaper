//! Coordinates: the core gives physical client pixels from the window's top-left; AppKit wants points from
//! the window's bottom-left ([`window_point`]).
//! Keys: the Mac key code is read back from the set-1 scan code (else the virtual-key code) through the
//! core's Mac table; `characters` is the typed text, or what AppKit gives a key that types none. Modifier
//! keys are `flagsChanged` events. Caps Lock and keys that have no Mac key code (Pause, Scroll Lock, Print
//! Screen) are not delivered.
//! Command shortcuts are not delivered: WKWebView resends a key press the page does not handle through
//! `-[NSApp sendEvent:]`, and NSApplication runs the main menu's key equivalents for it, so Cmd+Q, Cmd+H,
//! Cmd+W or Cmd+M typed on the desktop could quit, hide, close or minimise the app. Command itself still
//! goes, as `flagsChanged`.
//! A CGEvent scroll's `wheel1` is positive when the content scrolls toward its top and `wheel2` positive to the
//! left; arrows and the keypad carry `NSEventModifierFlagNumericPad`, function and navigation keys
//! `NSEventModifierFlagFunction`.

use as_wallpaper::Modifiers;

use super::mirror::{Action, Button, Key, Pointer};

pub(crate) const FLAG_SHIFT: u64 = 1 << 17;
pub(crate) const FLAG_CONTROL: u64 = 1 << 18;
pub(crate) const FLAG_OPTION: u64 = 1 << 19;
pub(crate) const FLAG_COMMAND: u64 = 1 << 20;
pub(crate) const FLAG_NUMERIC_PAD: u64 = 1 << 21;
pub(crate) const FLAG_FUNCTION: u64 = 1 << 23;

/// 100 pixels per 120 core units, as on WebView2.
const PIXELS_PER_NOTCH: f64 = 100.0;
const WHEEL_NOTCH: f64 = 120.0;

const KEYS: &[(u16, u32, u32)] = &[
    (0x00, 0x41, 0x1E),
    (0x01, 0x53, 0x1F),
    (0x02, 0x44, 0x20),
    (0x03, 0x46, 0x21),
    (0x04, 0x48, 0x23),
    (0x05, 0x47, 0x22),
    (0x06, 0x5A, 0x2C),
    (0x07, 0x58, 0x2D),
    (0x08, 0x43, 0x2E),
    (0x09, 0x56, 0x2F),
    (0x0A, 0xE2, 0x56),
    (0x0B, 0x42, 0x30),
    (0x0C, 0x51, 0x10),
    (0x0D, 0x57, 0x11),
    (0x0E, 0x45, 0x12),
    (0x0F, 0x52, 0x13),
    (0x10, 0x59, 0x15),
    (0x11, 0x54, 0x14),
    (0x12, 0x31, 0x02),
    (0x13, 0x32, 0x03),
    (0x14, 0x33, 0x04),
    (0x15, 0x34, 0x05),
    (0x16, 0x36, 0x07),
    (0x17, 0x35, 0x06),
    (0x18, 0xBB, 0x0D),
    (0x19, 0x39, 0x0A),
    (0x1A, 0x37, 0x08),
    (0x1B, 0xBD, 0x0C),
    (0x1C, 0x38, 0x09),
    (0x1D, 0x30, 0x0B),
    (0x1E, 0xDD, 0x1B),
    (0x1F, 0x4F, 0x18),
    (0x20, 0x55, 0x16),
    (0x21, 0xDB, 0x1A),
    (0x22, 0x49, 0x17),
    (0x23, 0x50, 0x19),
    (0x24, 0x0D, 0x1C),
    (0x25, 0x4C, 0x26),
    (0x26, 0x4A, 0x24),
    (0x27, 0xDE, 0x28),
    (0x28, 0x4B, 0x25),
    (0x29, 0xBA, 0x27),
    (0x2A, 0xDC, 0x2B),
    (0x2B, 0xBC, 0x33),
    (0x2C, 0xBF, 0x35),
    (0x2D, 0x4E, 0x31),
    (0x2E, 0x4D, 0x32),
    (0x2F, 0xBE, 0x34),
    (0x30, 0x09, 0x0F),
    (0x31, 0x20, 0x39),
    (0x32, 0xC0, 0x29),
    (0x33, 0x08, 0x0E),
    (0x35, 0x1B, 0x01),
    (0x36, 0x5C, 0xE05C),
    (0x37, 0x5B, 0xE05B),
    (0x38, 0xA0, 0x2A),
    (0x39, 0x14, 0x3A),
    (0x3A, 0xA4, 0x38),
    (0x3B, 0xA2, 0x1D),
    (0x3C, 0xA1, 0x36),
    (0x3D, 0xA5, 0xE038),
    (0x3E, 0xA3, 0xE01D),
    (0x40, 0x80, 0x68),
    (0x41, 0x6E, 0x53),
    (0x43, 0x6A, 0x37),
    (0x45, 0x6B, 0x4E),
    (0x47, 0x90, 0xE045),
    (0x48, 0xAF, 0xE030),
    (0x49, 0xAE, 0xE02E),
    (0x4A, 0xAD, 0xE020),
    (0x4B, 0x6F, 0xE035),
    (0x4C, 0x0D, 0xE01C),
    (0x4E, 0x6D, 0x4A),
    (0x4F, 0x81, 0x69),
    (0x50, 0x82, 0x6A),
    (0x51, 0x92, 0x59),
    (0x52, 0x60, 0x52),
    (0x53, 0x61, 0x4F),
    (0x54, 0x62, 0x50),
    (0x55, 0x63, 0x51),
    (0x56, 0x64, 0x4B),
    (0x57, 0x65, 0x4C),
    (0x58, 0x66, 0x4D),
    (0x59, 0x67, 0x47),
    (0x5A, 0x83, 0x6B),
    (0x5B, 0x68, 0x48),
    (0x5C, 0x69, 0x49),
    (0x5D, 0xDC, 0x7D),
    (0x5E, 0xC1, 0x73),
    (0x5F, 0x6C, 0x7E),
    (0x60, 0x74, 0x3F),
    (0x61, 0x75, 0x40),
    (0x62, 0x76, 0x41),
    (0x63, 0x72, 0x3D),
    (0x64, 0x77, 0x42),
    (0x65, 0x78, 0x43),
    (0x66, 0x19, 0x71),
    (0x67, 0x7A, 0x57),
    (0x68, 0x15, 0x72),
    (0x69, 0x7C, 0x64),
    (0x6A, 0x7F, 0x67),
    (0x6B, 0x7D, 0x65),
    (0x6D, 0x79, 0x44),
    (0x6E, 0x5D, 0xE05D),
    (0x6F, 0x7B, 0x58),
    (0x71, 0x7E, 0x66),
    (0x72, 0x2D, 0xE052),
    (0x73, 0x24, 0xE047),
    (0x74, 0x21, 0xE049),
    (0x75, 0x2E, 0xE053),
    (0x76, 0x73, 0x3E),
    (0x77, 0x23, 0xE04F),
    (0x78, 0x71, 0x3C),
    (0x79, 0x22, 0xE051),
    (0x7A, 0x70, 0x3B),
    (0x7B, 0x25, 0xE04B),
    (0x7C, 0x27, 0xE04D),
    (0x7D, 0x28, 0xE050),
    (0x7E, 0x26, 0xE048),
];

fn is_keypad_code(code: u16) -> bool {
    matches!(
        code,
        0x41 | 0x43 | 0x45 | 0x47 | 0x4B | 0x4C | 0x4E | 0x51..=0x5C | 0x5F
    )
}

pub(crate) fn key_code(vk: u32, scan: u32) -> Option<u16> {
    let by_scan = (scan != 0)
        .then(|| KEYS.iter().find(|(_, _, s)| *s == scan))
        .flatten();
    let vk = match vk {
        0x10 => 0xA0,
        0x11 => 0xA2,
        0x12 => 0xA4,
        other => other,
    };
    by_scan
        .or_else(|| KEYS.iter().find(|(_, v, _)| *v == vk))
        .map(|(code, _, _)| *code)
}

fn modifier_flag(vk: u32) -> Option<u64> {
    match vk {
        0x10 | 0xA0 | 0xA1 => Some(FLAG_SHIFT),
        0x11 | 0xA2 | 0xA3 => Some(FLAG_CONTROL),
        0x12 | 0xA4 | 0xA5 => Some(FLAG_OPTION),
        0x5B | 0x5C => Some(FLAG_COMMAND),
        _ => None,
    }
}

pub(crate) fn flags(modifiers: &Modifiers) -> u64 {
    let mut flags = 0;
    if modifiers.shift {
        flags |= FLAG_SHIFT;
    }
    if modifiers.control {
        flags |= FLAG_CONTROL;
    }
    if modifiers.alt {
        flags |= FLAG_OPTION;
    }
    if modifiers.meta {
        flags |= FLAG_COMMAND;
    }
    flags
}

fn function_char(vk: u32, scan: u32, shift: bool) -> Option<char> {
    let code = match vk {
        0x08 => 0x7F,
        0x09 if shift => 0x19,
        0x09 => 0x09,
        0x0D if scan == 0xE01C => 0x03,
        0x0D => 0x0D,
        0x1B => 0x1B,
        0x0C | 0x90 => 0xF739,
        0x13 => 0xF730,
        0x21 => 0xF72C,
        0x22 => 0xF72D,
        0x23 => 0xF72B,
        0x24 => 0xF729,
        0x25 => 0xF702,
        0x26 => 0xF700,
        0x27 => 0xF703,
        0x28 => 0xF701,
        0x2C => 0xF72E,
        0x2D => 0xF727,
        0x2E => 0xF728,
        0x5D => 0xF735,
        0x70..=0x87 => 0xF704 + (vk - 0x70),
        0x91 => 0xF72F,
        _ => return None,
    };
    char::from_u32(code)
}

fn us_char(vk: u32, shift: bool) -> Option<char> {
    match vk {
        0x20 => Some(' '),
        0x60..=0x69 => char::from_u32(vk - 0x30),
        0x6A => Some('*'),
        0x6B => Some('+'),
        0x6D => Some('-'),
        0x6E => Some('.'),
        0x6F => Some('/'),
        _ => super::mirror::us_char(vk, shift),
    }
}

pub(crate) fn characters(key: &Key) -> (String, String) {
    let shift = key.modifiers.shift;
    let other = key.modifiers.control || key.modifiers.alt || key.modifiers.meta;
    if let Some(text) = &key.text {
        let ignoring = if other {
            us_char(key.vk, shift).map_or_else(|| text.clone(), String::from)
        } else {
            text.clone()
        };
        return (text.clone(), ignoring);
    }
    if let Some(c) = function_char(key.vk, key.scan, shift) {
        return (c.to_string(), c.to_string());
    }
    match us_char(key.vk, shift) {
        Some(c) => {
            let typed = if key.modifiers.control && c.is_ascii_alphabetic() {
                char::from(c.to_ascii_lowercase() as u8 - b'a' + 1)
            } else {
                c
            };
            (typed.to_string(), c.to_string())
        }
        None => (String::new(), String::new()),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NsButton {
    Left,
    Right,
    Other(i64),
}

impl NsButton {
    fn of(button: Button) -> Self {
        match button {
            Button::Left => Self::Left,
            Button::Right => Self::Right,
            Button::Middle => Self::Other(2),
            Button::Back => Self::Other(3),
            Button::Forward => Self::Other(4),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MouseKind {
    Entered,
    Exited,
    Moved,
    Dragged(NsButton),
    Down(NsButton),
    Up(NsButton),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NsMouse {
    pub kind: MouseKind,
    pub x: f64,
    pub y: f64,
    pub flags: u64,
    pub clicks: i64,
    pub pressure: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NsScroll {
    pub x: f64,
    pub y: f64,
    pub flags: u64,
    pub vertical: i32,
    pub horizontal: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyKind {
    Down,
    Up,
    FlagsChanged,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NsKey {
    pub kind: KeyKind,
    pub key_code: u16,
    pub characters: String,
    pub ignoring: String,
    pub flags: u64,
    pub repeat: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum NsInput {
    Mouse(NsMouse),
    Scroll(NsScroll),
    Key(NsKey),
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(crate) struct Wheel {
    rest_x: f64,
    rest_y: f64,
}

fn take(rest: &mut f64, pixels: f64) -> i32 {
    if !pixels.is_finite() {
        return 0;
    }
    if pixels != 0.0 && rest.signum() != pixels.signum() {
        *rest = 0.0;
    }
    let total = *rest + pixels;
    let whole = (total + total.signum() * 1e-9).trunc();
    *rest = total - whole;
    whole.clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

pub(crate) fn window_point(x: f64, y: f64, height: f64) -> (f64, f64) {
    (x, height - y)
}

pub(crate) fn describe(action: Action, scale: f64, wheel: &mut Wheel) -> Option<NsInput> {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    match action {
        Action::Pointer {
            kind,
            x,
            y,
            modifiers,
            held,
        } => {
            let (x, y) = (f64::from(x) / scale, f64::from(y) / scale);
            let flags = flags(&modifiers);
            let mouse = |kind, clicks, pressure| {
                Some(NsInput::Mouse(NsMouse {
                    kind,
                    x,
                    y,
                    flags,
                    clicks,
                    pressure,
                }))
            };
            match kind {
                Pointer::Enter => mouse(MouseKind::Entered, 0, 0.0),
                Pointer::Leave => {
                    *wheel = Wheel::default();
                    mouse(MouseKind::Exited, 0, 0.0)
                }
                Pointer::Move => match held.first() {
                    None => mouse(MouseKind::Moved, 0, 0.0),
                    Some(button) => mouse(MouseKind::Dragged(NsButton::of(button)), 0, 1.0),
                },
                Pointer::Down { button, clicks } => mouse(
                    MouseKind::Down(NsButton::of(button)),
                    i64::from(clicks),
                    1.0,
                ),
                Pointer::Up { button, clicks } => {
                    mouse(MouseKind::Up(NsButton::of(button)), i64::from(clicks), 0.0)
                }
                Pointer::Wheel { dx, dy } => {
                    let per_unit = PIXELS_PER_NOTCH / WHEEL_NOTCH;
                    Some(NsInput::Scroll(NsScroll {
                        x,
                        y,
                        flags,
                        vertical: take(&mut wheel.rest_y, f64::from(dy) * per_unit),
                        horizontal: take(&mut wheel.rest_x, -f64::from(dx) * per_unit),
                    }))
                }
            }
        }
        Action::Key(key) => describe_key(&key).map(NsInput::Key),
    }
}

fn describe_key(key: &Key) -> Option<NsKey> {
    if key.vk == 0x14 {
        return None;
    }
    let key_code = key_code(key.vk, key.scan)?;
    let mut flags = flags(&key.modifiers);
    let modifier = modifier_flag(key.vk);
    if modifier.is_none() && key.modifiers.meta {
        return None;
    }
    if let Some(flag) = modifier {
        if key.down {
            flags |= flag;
        } else {
            flags &= !flag;
        }
        return Some(NsKey {
            kind: KeyKind::FlagsChanged,
            key_code,
            characters: String::new(),
            ignoring: String::new(),
            flags,
            repeat: false,
        });
    }
    let (characters, ignoring) = characters(key);
    let function = characters
        .chars()
        .next()
        .is_some_and(|c| ('\u{F700}'..='\u{F8FF}').contains(&c));
    let arrow = matches!(key_code, 0x7B..=0x7E);
    if function {
        flags |= FLAG_FUNCTION;
    }
    if arrow || is_keypad_code(key_code) {
        flags |= FLAG_NUMERIC_PAD;
    }
    Some(NsKey {
        kind: if key.down { KeyKind::Down } else { KeyKind::Up },
        key_code,
        characters,
        ignoring,
        flags,
        repeat: key.repeat,
    })
}

#[cfg(test)]
mod tests {
    use super::super::mirror::Buttons;
    use super::*;

    fn none() -> Modifiers {
        Modifiers::default()
    }

    fn pointer(kind: Pointer, x: i32, y: i32, held: Buttons) -> Action {
        Action::Pointer {
            kind,
            x,
            y,
            modifiers: none(),
            held,
        }
    }

    fn mouse(action: Action, scale: f64) -> NsMouse {
        match describe(action, scale, &mut Wheel::default()) {
            Some(NsInput::Mouse(mouse)) => mouse,
            other => panic!("not a mouse event: {other:?}"),
        }
    }

    fn key(vk: u32, scan: u32, down: bool, text: Option<&str>, modifiers: Modifiers) -> Key {
        Key {
            vk,
            scan,
            down,
            repeat: false,
            text: text.map(String::from),
            modifiers,
        }
    }

    fn ns_key(key: Key) -> Option<NsKey> {
        match describe(Action::Key(key), 1.0, &mut Wheel::default()) {
            Some(NsInput::Key(key)) => Some(key),
            None => None,
            other => panic!("not a key: {other:?}"),
        }
    }

    #[test]
    fn every_entry_of_the_cores_table_reads_back() {
        for (mac, vk, scan) in KEYS {
            assert_eq!(key_code(*vk, *scan), Some(*mac), "{mac:#x}");
        }
        for (index, (_, _, scan)) in KEYS.iter().enumerate() {
            assert!(
                KEYS[index + 1..].iter().all(|(_, _, other)| other != scan),
                "scan {scan:#x} twice"
            );
        }
    }

    #[test]
    fn key_codes_come_from_the_scan_code_first() {
        assert_eq!(key_code(0x41, 0x1E), Some(0x00));
        assert_eq!(key_code(0x51, 0x1E), Some(0x00));
        assert_eq!(key_code(0x51, 0), Some(0x0C));
        assert_eq!(key_code(0x10, 0), Some(0x38), "generic Shift is left");
        assert_eq!(key_code(0x10, 0x36), Some(0x3C), "right Shift by scan");
        assert_eq!(key_code(0x0D, 0xE01C), Some(0x4C), "keypad Enter");
        assert_eq!(key_code(0x0D, 0x1C), Some(0x24), "Return");
        assert_eq!(key_code(0x25, 0x4B), Some(0x56));
        assert_eq!(key_code(0x13, 0x45), None, "Pause");
        assert_eq!(key_code(0xFF, 0), None);
    }

    #[test]
    fn points_divide_by_the_scale_and_flip_for_the_window() {
        let moved = mouse(pointer(Pointer::Move, 300, 150, Buttons::default()), 2.0);
        assert_eq!(moved.kind, MouseKind::Moved);
        assert_eq!((moved.x, moved.y), (150.0, 75.0));
        assert_eq!(window_point(moved.x, moved.y, 900.0), (150.0, 825.0));
        let bad = mouse(pointer(Pointer::Move, 30, 40, Buttons::default()), 0.0);
        assert_eq!((bad.x, bad.y), (30.0, 40.0));
    }

    #[test]
    fn buttons_and_drags_pick_their_events() {
        let down = mouse(
            pointer(
                Pointer::Down {
                    button: Button::Left,
                    clicks: 2,
                },
                0,
                0,
                Buttons::default(),
            ),
            1.0,
        );
        assert_eq!(down.kind, MouseKind::Down(NsButton::Left));
        assert_eq!((down.clicks, down.pressure), (2, 1.0));
        let up = mouse(
            pointer(
                Pointer::Up {
                    button: Button::Back,
                    clicks: 1,
                },
                0,
                0,
                Buttons::default(),
            ),
            1.0,
        );
        assert_eq!(up.kind, MouseKind::Up(NsButton::Other(3)));
        assert_eq!(up.pressure, 0.0);
        let drag = mouse(
            pointer(Pointer::Move, 0, 0, Buttons::of(&[Button::Right])),
            1.0,
        );
        assert_eq!(drag.kind, MouseKind::Dragged(NsButton::Right));
        let middle = mouse(
            pointer(Pointer::Move, 0, 0, Buttons::of(&[Button::Middle])),
            1.0,
        );
        assert_eq!(middle.kind, MouseKind::Dragged(NsButton::Other(2)));
        assert_eq!(
            mouse(pointer(Pointer::Enter, 0, 0, Buttons::default()), 1.0).kind,
            MouseKind::Entered
        );
        assert_eq!(
            mouse(pointer(Pointer::Leave, 0, 0, Buttons::default()), 1.0).kind,
            MouseKind::Exited
        );
    }

    fn scroll(wheel: &mut Wheel, dx: i32, dy: i32) -> (i32, i32) {
        match describe(
            pointer(Pointer::Wheel { dx, dy }, 0, 0, Buttons::default()),
            1.0,
            wheel,
        ) {
            Some(NsInput::Scroll(scroll)) => (scroll.horizontal, scroll.vertical),
            other => panic!("not a scroll: {other:?}"),
        }
    }

    #[test]
    fn a_notch_scrolls_100_pixels_with_cgevent_signs() {
        let mut wheel = Wheel::default();
        assert_eq!(scroll(&mut wheel, 0, 120), (0, 100));
        assert_eq!(scroll(&mut wheel, 0, -240), (0, -200));
        assert_eq!(scroll(&mut wheel, 120, 0), (-100, 0), "right is negative");
    }

    #[test]
    fn scroll_fractions_carry_over() {
        let mut wheel = Wheel::default();
        let mut total = 0;
        for _ in 0..12 {
            total += scroll(&mut wheel, 0, 10).1;
        }
        assert_eq!(total, 100);
        assert_eq!(scroll(&mut wheel, 0, 1).1, 0);
        assert_eq!(scroll(&mut wheel, 0, -1).1, 0);
    }

    #[test]
    fn typed_text_is_the_characters() {
        let a = ns_key(key(0x41, 0x1E, true, Some("a"), none())).unwrap();
        assert_eq!(a.kind, KeyKind::Down);
        assert_eq!(a.key_code, 0x00);
        assert_eq!((a.characters.as_str(), a.ignoring.as_str()), ("a", "a"));
        assert_eq!(a.flags, 0);
        let shifted = Modifiers {
            shift: true,
            ..none()
        };
        let b = ns_key(key(0x42, 0x30, true, Some("B"), shifted)).unwrap();
        assert_eq!((b.characters.as_str(), b.ignoring.as_str()), ("B", "B"));
        assert_eq!(b.flags, FLAG_SHIFT);
        let option = Modifiers {
            alt: true,
            ..none()
        };
        let ring = ns_key(key(0x41, 0x1E, true, Some("å"), option)).unwrap();
        assert_eq!(
            (ring.characters.as_str(), ring.ignoring.as_str()),
            ("å", "a")
        );
        let up = ns_key(key(0x41, 0x1E, false, Some("a"), none())).unwrap();
        assert_eq!(up.kind, KeyKind::Up);
    }

    #[test]
    fn keys_without_text_get_appkit_characters() {
        let left = ns_key(key(0x25, 0xE04B, true, None, none())).unwrap();
        assert_eq!(left.key_code, 0x7B);
        assert_eq!(left.characters, "\u{F702}");
        assert_eq!(left.flags, FLAG_FUNCTION | FLAG_NUMERIC_PAD);
        let backspace = ns_key(key(0x08, 0x0E, true, None, none())).unwrap();
        assert_eq!(backspace.characters, "\u{7F}");
        assert_eq!(backspace.key_code, 0x33);
        let enter = ns_key(key(0x0D, 0xE01C, true, Some("\r"), none())).unwrap();
        assert_eq!(enter.key_code, 0x4C);
        assert_eq!(enter.flags, FLAG_NUMERIC_PAD);
        let f5 = ns_key(key(0x74, 0x3F, true, None, none())).unwrap();
        assert_eq!(f5.characters, "\u{F708}");
        let control = Modifiers {
            control: true,
            ..none()
        };
        let select_all = ns_key(key(0x41, 0x1E, true, None, control)).unwrap();
        assert_eq!(select_all.characters, "\u{1}");
        assert_eq!(select_all.ignoring, "a");
        assert_eq!(select_all.flags, FLAG_CONTROL);
        let keypad = ns_key(key(0x67, 0x47, true, Some("7"), none())).unwrap();
        assert_eq!(keypad.key_code, 0x59);
        assert_eq!(keypad.flags, FLAG_NUMERIC_PAD);
    }

    #[test]
    fn modifier_keys_are_flags_changed_with_their_own_flag() {
        let shift_down = ns_key(key(0xA0, 0x2A, true, None, none())).unwrap();
        assert_eq!(shift_down.kind, KeyKind::FlagsChanged);
        assert_eq!(shift_down.key_code, 0x38);
        assert_eq!(shift_down.flags, FLAG_SHIFT);
        assert!(shift_down.characters.is_empty());
        let held = Modifiers {
            meta: true,
            ..none()
        };
        let command_up = ns_key(key(0x5B, 0xE05B, false, None, held)).unwrap();
        assert_eq!(command_up.key_code, 0x37);
        assert_eq!(command_up.flags, 0);
    }

    #[test]
    fn command_shortcuts_are_not_delivered_but_command_is() {
        let command = Modifiers {
            meta: true,
            ..none()
        };
        for (vk, scan) in [(0x51, 0x10), (0x48, 0x23), (0x57, 0x11), (0x4D, 0x32)] {
            for down in [true, false] {
                assert_eq!(
                    ns_key(key(vk, scan, down, None, command)),
                    None,
                    "Cmd+{vk:#x} down {down}"
                );
            }
        }
        let shift_command = Modifiers {
            shift: true,
            meta: true,
            ..none()
        };
        assert_eq!(ns_key(key(0x74, 0x3F, true, None, shift_command)), None);
        assert_eq!(ns_key(key(0x09, 0x0F, true, Some("\t"), command)), None);
        let command_down = ns_key(key(0x5B, 0xE05B, true, None, command)).unwrap();
        assert_eq!(command_down.kind, KeyKind::FlagsChanged);
        assert_eq!(command_down.flags, FLAG_COMMAND);
        let shift_down = ns_key(key(0xA0, 0x2A, true, None, shift_command)).unwrap();
        assert_eq!(shift_down.kind, KeyKind::FlagsChanged);
        assert_eq!(shift_down.flags, FLAG_SHIFT | FLAG_COMMAND);
        assert!(ns_key(key(0x51, 0x10, true, Some("q"), none())).is_some());
        let control = Modifiers {
            control: true,
            ..none()
        };
        assert!(ns_key(key(0x51, 0x10, true, None, control)).is_some());
    }

    #[test]
    fn caps_lock_and_keys_without_a_mac_code_are_not_delivered() {
        assert_eq!(ns_key(key(0x14, 0x3A, true, None, none())), None);
        assert_eq!(ns_key(key(0x13, 0x45, true, None, none())), None);
        assert_eq!(ns_key(key(0x91, 0x46, true, None, none())), None);
    }
}
