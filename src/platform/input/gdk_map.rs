//! Coordinates: GDK works in logical pixels, physical divided by the window's GDK scale (`GDK_SCALE` or the
//! desktop's window scaling), never by the core's monitor scale (Xft DPI / 96): with a fractional desktop
//! scale GDK keeps scale 1 and enlarges fonts.
//! Clicks: WebKitGTK counts clicks itself, so a core double click goes as one `GDK_2BUTTON_PRESS` (a plain
//! press first would make a second DOM `mousedown`), and a single click WebKitGTK would count on gets a time
//! past the double-click time of the press before it ([`Clock`]).
//! Times: an event carries the low 32 bits of a 64-bit millisecond clock, as X server times do; WebKitGTK
//! compares by wrapping subtraction, so times keep advancing across the 32-bit wrap.
//! Wheel: GDK's smooth deltas are one notch per 1.0 with positive `delta_y` scrolling down; the core's are
//! 120 a notch with positive `delta_y` away from the user: `delta_y = -dy / 120`, `delta_x = dx / 120`.
//! Keys: the hardware keycode is the evdev code plus 8, read back from the set-1 scan code (the inverse of
//! the core's X11 table).
//! Sent keys: WebKitGTK hands an unhandled key press back to GTK as a copy; [`SentKeys`] remembers each
//! mirrored press so `gtk.rs` can recognise the copy. Nothing expires by time: a stalled web process answers
//! late.

use std::collections::VecDeque;

use as_wallpaper::Modifiers;

use super::mirror::{us_char, Action, Button, Buttons, Key, Pointer};

pub(crate) const SHIFT_MASK: u32 = 1;
pub(crate) const CONTROL_MASK: u32 = 1 << 2;
pub(crate) const MOD1_MASK: u32 = 1 << 3;
pub(crate) const MOD4_MASK: u32 = 1 << 6;
pub(crate) const BUTTON1_MASK: u32 = 1 << 8;
pub(crate) const BUTTON2_MASK: u32 = 1 << 9;
pub(crate) const BUTTON3_MASK: u32 = 1 << 10;
pub(crate) const SUPER_MASK: u32 = 1 << 26;
pub(crate) const META_MASK: u32 = 1 << 28;

pub(crate) const VOID_SYMBOL: u32 = 0x00FF_FFFF;

const WHEEL_NOTCH: f64 = 120.0;

/// Meta (the Windows key, Command) is Super on X11: GDK reports it as Mod4 with the Super and Meta virtual
/// bits.
pub(crate) fn state(modifiers: &Modifiers, held: Buttons) -> u32 {
    let mut state = 0;
    if modifiers.shift {
        state |= SHIFT_MASK;
    }
    if modifiers.control {
        state |= CONTROL_MASK;
    }
    if modifiers.alt {
        state |= MOD1_MASK;
    }
    if modifiers.meta {
        state |= MOD4_MASK | SUPER_MASK | META_MASK;
    }
    for (button, mask) in [
        (Button::Left, BUTTON1_MASK),
        (Button::Middle, BUTTON2_MASK),
        (Button::Right, BUTTON3_MASK),
    ] {
        if held.contains(button) {
            state |= mask;
        }
    }
    state
}

pub(crate) const fn button_number(button: Button) -> u32 {
    match button {
        Button::Left => 1,
        Button::Middle => 2,
        Button::Right => 3,
        Button::Back => 8,
        Button::Forward => 9,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Press {
    Single,
    Double,
    Triple,
}

impl Press {
    fn of(clicks: u32) -> Self {
        match clicks {
            0 | 1 => Self::Single,
            2 => Self::Double,
            _ => Self::Triple,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DoubleClick {
    pub time: u32,
    pub distance: u32,
}

impl Default for DoubleClick {
    fn default() -> Self {
        Self {
            time: 400,
            distance: 5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LastPress {
    time: u64,
    button: u32,
    x: i32,
    y: i32,
}

impl LastPress {
    fn counts_on(&self, time: u64, button: u32, (x, y): (f64, f64), settings: DoubleClick) -> bool {
        let near =
            |now: f64, then: i32| (now - f64::from(then)).abs() < f64::from(settings.distance);
        button == self.button
            && time.saturating_sub(self.time) < u64::from(settings.time)
            && near(x, self.x)
            && near(y, self.y)
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Clock {
    last: u64,
    last_press: Option<LastPress>,
}

impl Clock {
    pub fn tick(&mut self, now: u64) -> u32 {
        self.last = now.max(self.last);
        event_time(self.last)
    }

    pub fn press(
        &mut self,
        now: u64,
        clicks: u32,
        button: u32,
        point: (f64, f64),
        settings: DoubleClick,
    ) -> u32 {
        self.last = now.max(self.last);
        let mut time = self.last;
        if Press::of(clicks) == Press::Single {
            if let Some(previous) = self.last_press {
                if previous.counts_on(time, button, point, settings) {
                    time = previous
                        .time
                        .saturating_add(u64::from(settings.time))
                        .saturating_add(1);
                    self.last = time;
                }
            }
        }
        self.last_press = Some(LastPress {
            time,
            button,
            x: point.0 as i32,
            y: point.1 as i32,
        });
        event_time(time)
    }
}

pub(crate) const fn event_time(ms: u64) -> u32 {
    // Truncation is the point.
    ms as u32
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PointerKind {
    Enter,
    /// Delivered as a leave at (-1, -1): WebKitGTK turns a leave into a move at its coordinates, and only a
    /// point outside the view ends `:hover`.
    Leave,
    Motion,
    Press {
        button: u32,
        press: Press,
    },
    Release {
        button: u32,
    },
    Scroll {
        dx: f64,
        dy: f64,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GdkPointer {
    pub kind: PointerKind,
    pub x: f64,
    pub y: f64,
    pub state: u32,
    pub time: u32,
}

impl GdkPointer {
    pub fn in_view(&self, offset: (f64, f64)) -> (f64, f64) {
        match self.kind {
            PointerKind::Leave => (-1.0, -1.0),
            _ => (self.x - offset.0, self.y - offset.1),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GdkKey {
    pub press: bool,
    pub keyval: u32,
    pub keycode: u16,
    pub state: u32,
    pub string: String,
    pub is_modifier: bool,
    pub time: u32,
}

impl GdkKey {
    pub fn stamp(&self) -> KeyStamp {
        KeyStamp {
            time: self.time,
            keycode: self.keycode,
            keyval: self.keyval,
            state: self.state,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KeyStamp {
    pub time: u32,
    pub keycode: u16,
    pub keyval: u32,
    pub state: u32,
}

/// It drops by order, never by age: a stalled web process answers late.
pub(crate) const SENT_LIMIT: usize = 1024;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct SentKeys {
    stamps: VecDeque<KeyStamp>,
}

impl SentKeys {
    pub fn record(&mut self, stamp: KeyStamp) {
        if self.stamps.len() >= SENT_LIMIT {
            self.stamps.pop_front();
        }
        self.stamps.push_back(stamp);
    }

    /// WebKit answers key events in order, so presses recorded before it were answered and will not come
    /// back.
    pub fn take(&mut self, stamp: &KeyStamp) -> bool {
        match self.stamps.iter().position(|sent| sent == stamp) {
            Some(index) => {
                self.stamps.drain(..=index);
                true
            }
            None => false,
        }
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.stamps.len()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum GdkInput {
    Pointer(GdkPointer),
    Key(GdkKey),
}

pub(crate) fn describe(
    action: Action,
    scale: f64,
    clock: &mut Clock,
    now: u64,
    double_click: DoubleClick,
) -> GdkInput {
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
            let (kind, time) = match kind {
                Pointer::Enter => (PointerKind::Enter, clock.tick(now)),
                Pointer::Leave => (PointerKind::Leave, clock.tick(now)),
                Pointer::Move => (PointerKind::Motion, clock.tick(now)),
                Pointer::Down { button, clicks } => (
                    PointerKind::Press {
                        button: button_number(button),
                        press: Press::of(clicks),
                    },
                    clock.press(now, clicks, button_number(button), (x, y), double_click),
                ),
                Pointer::Up { button, .. } => (
                    PointerKind::Release {
                        button: button_number(button),
                    },
                    clock.tick(now),
                ),
                Pointer::Wheel { dx, dy } => (
                    PointerKind::Scroll {
                        dx: f64::from(dx) / WHEEL_NOTCH,
                        dy: -f64::from(dy) / WHEEL_NOTCH,
                    },
                    clock.tick(now),
                ),
            };
            GdkInput::Pointer(GdkPointer {
                kind,
                x,
                y,
                state: state(&modifiers, held),
                time,
            })
        }
        Action::Key(key) => GdkInput::Key(describe_key(&key, clock.tick(now))),
    }
}

fn describe_key(key: &Key, time: u32) -> GdkKey {
    let keyval = keyval(key.vk, key.scan, key.text.as_deref(), &key.modifiers);
    GdkKey {
        press: key.down,
        keyval,
        keycode: hardware_keycode(key.scan),
        state: state(&key.modifiers, Buttons::default()),
        string: key.text.clone().unwrap_or_default(),
        is_modifier: is_modifier(keyval),
        time,
    }
}

pub(crate) fn keyval(vk: u32, scan: u32, text: Option<&str>, modifiers: &Modifiers) -> u32 {
    if let Some(keyval) = named_keyval(vk, scan, modifiers.shift) {
        return keyval;
    }
    let mut chars = text.unwrap_or_default().chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return char_keyval(c);
    }
    us_char(vk, modifiers.shift)
        .map(char_keyval)
        .unwrap_or(VOID_SYMBOL)
}

pub(crate) fn char_keyval(c: char) -> u32 {
    let code = u32::from(c);
    match code {
        0x20..=0x7E | 0xA0..=0xFF => code,
        _ => 0x0100_0000 + code,
    }
}

fn is_keypad_scan(scan: u32) -> bool {
    matches!(scan, 0x47..=0x53)
}

fn named_keyval(vk: u32, scan: u32, shift: bool) -> Option<u32> {
    let keypad = is_keypad_scan(scan);
    let keyval = match vk {
        0x08 => 0xFF08,
        0x09 if shift => 0xFE20,
        0x09 => 0xFF09,
        0x0C if keypad => 0xFF9D,
        0x0C => 0xFF0B,
        0x0D if scan == 0xE01C => 0xFF8D,
        0x0D => 0xFF0D,
        0x10 if scan == 0x36 => 0xFFE2,
        0x10 => 0xFFE1,
        0x11 if scan == 0xE01D => 0xFFE4,
        0x11 => 0xFFE3,
        0x12 if scan == 0xE038 => 0xFFEA,
        0x12 => 0xFFE9,
        0x13 => 0xFF13,
        0x14 => 0xFFE5,
        0x1B => 0xFF1B,
        0x20 => 0x20,
        0x21 if keypad => 0xFF9A,
        0x21 => 0xFF55,
        0x22 if keypad => 0xFF9B,
        0x22 => 0xFF56,
        0x23 if keypad => 0xFF9C,
        0x23 => 0xFF57,
        0x24 if keypad => 0xFF95,
        0x24 => 0xFF50,
        0x25 if keypad => 0xFF96,
        0x25 => 0xFF51,
        0x26 if keypad => 0xFF97,
        0x26 => 0xFF52,
        0x27 if keypad => 0xFF98,
        0x27 => 0xFF53,
        0x28 if keypad => 0xFF99,
        0x28 => 0xFF54,
        0x2C => 0xFF61,
        0x2D if keypad => 0xFF9E,
        0x2D => 0xFF63,
        0x2E if keypad => 0xFF9F,
        0x2E => 0xFFFF,
        0x5B => 0xFFEB,
        0x5C => 0xFFEC,
        0x5D => 0xFF67,
        0x60..=0x69 => 0xFFB0 + (vk - 0x60),
        0x6A => 0xFFAA,
        0x6B => 0xFFAB,
        0x6C => 0xFFAC,
        0x6D => 0xFFAD,
        0x6E => 0xFFAE,
        0x6F => 0xFFAF,
        0x70..=0x87 => 0xFFBE + (vk - 0x70),
        0x90 => 0xFF7F,
        0x91 => 0xFF14,
        0x92 => 0xFFBD,
        0xA0 => 0xFFE1,
        0xA1 => 0xFFE2,
        0xA2 => 0xFFE3,
        0xA3 => 0xFFE4,
        0xA4 => 0xFFE9,
        0xA5 => 0xFFEA,
        0xAD => 0x1008_FF12,
        0xAE => 0x1008_FF11,
        0xAF => 0x1008_FF13,
        0xB0 => 0x1008_FF17,
        0xB1 => 0x1008_FF16,
        0xB2 => 0x1008_FF15,
        0xB3 => 0x1008_FF14,
        _ => return None,
    };
    Some(keyval)
}

pub(crate) fn is_modifier(keyval: u32) -> bool {
    matches!(keyval, 0xFFE1..=0xFFEE | 0xFE01..=0xFE0F | 0xFF7E | 0xFF7F)
}

const EXTENDED: &[(u8, u16)] = &[
    (0x45, 69),
    (0x1C, 96),
    (0x1D, 97),
    (0x35, 98),
    (0x37, 99),
    (0x38, 100),
    (0x47, 102),
    (0x48, 103),
    (0x49, 104),
    (0x4B, 105),
    (0x4D, 106),
    (0x4F, 107),
    (0x50, 108),
    (0x51, 109),
    (0x52, 110),
    (0x53, 111),
    (0x20, 113),
    (0x2E, 114),
    (0x30, 115),
    (0x5B, 125),
    (0x5C, 126),
    (0x5D, 127),
    (0x19, 163),
    (0x22, 164),
    (0x10, 165),
    (0x24, 166),
];

/// Pause is plain 0x45 (Num Lock is the extended one).
const PLAIN: &[(u8, u16)] = &[
    (0x45, 119),
    (0x73, 89),
    (0x79, 92),
    (0x70, 93),
    (0x7B, 94),
    (0x59, 117),
    (0x7E, 121),
    (0x72, 122),
    (0x71, 123),
    (0x7D, 124),
    (0x76, 194),
];

pub(crate) fn evdev(scan: u32) -> Option<u16> {
    let code = u8::try_from(scan & 0xFF).ok()?;
    match scan & !0xFF {
        0xE000 => EXTENDED
            .iter()
            .find(|(scan, _)| *scan == code)
            .map(|(_, evdev)| *evdev),
        0 => PLAIN
            .iter()
            .find(|(scan, _)| *scan == code)
            .map(|(_, evdev)| *evdev)
            .or(match code {
                1..=83 | 0x56..=0x58 => Some(u16::from(code)),
                0x64..=0x6E => Some(183 + u16::from(code - 0x64)),
                _ => None,
            }),
        _ => None,
    }
}

pub(crate) fn hardware_keycode(scan: u32) -> u16 {
    evdev(scan).map_or(0, |evdev| evdev + 8)
}

#[cfg(test)]
mod tests {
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

    fn describe_pointer(action: Action, scale: f64, clock: &mut Clock, now: u64) -> GdkPointer {
        match describe(action, scale, clock, now, DoubleClick::default()) {
            GdkInput::Pointer(pointer) => pointer,
            GdkInput::Key(_) => panic!("a key"),
        }
    }

    #[test]
    fn coordinates_divide_by_the_gdk_scale() {
        let mut clock = Clock::default();
        let motion = describe_pointer(
            pointer(Pointer::Move, 300, 150, Buttons::default()),
            2.0,
            &mut clock,
            1,
        );
        assert_eq!(motion.kind, PointerKind::Motion);
        assert_eq!((motion.x, motion.y), (150.0, 75.0));
        assert_eq!(motion.in_view((10.0, 20.0)), (140.0, 55.0));
        let bad = describe_pointer(
            pointer(Pointer::Move, 30, 40, Buttons::default()),
            f64::NAN,
            &mut clock,
            1,
        );
        assert_eq!((bad.x, bad.y), (30.0, 40.0));
    }

    #[test]
    fn a_leave_is_outside_the_view() {
        let mut clock = Clock::default();
        let leave = describe_pointer(
            pointer(Pointer::Leave, 300, 150, Buttons::default()),
            1.0,
            &mut clock,
            1,
        );
        assert_eq!(leave.kind, PointerKind::Leave);
        assert_eq!(leave.in_view((0.0, 0.0)), (-1.0, -1.0));
    }

    #[test]
    fn state_carries_modifiers_and_held_buttons() {
        let all = Modifiers {
            shift: true,
            control: true,
            alt: true,
            meta: true,
        };
        assert_eq!(
            state(&all, Buttons::default()),
            SHIFT_MASK | CONTROL_MASK | MOD1_MASK | MOD4_MASK | SUPER_MASK | META_MASK
        );
        assert_eq!(
            state(
                &none(),
                Buttons::of(&[Button::Left, Button::Right, Button::Back])
            ),
            BUTTON1_MASK | BUTTON3_MASK
        );
        assert_eq!(state(&none(), Buttons::of(&[Button::Middle])), BUTTON2_MASK);
    }

    #[test]
    fn buttons_have_gdk_numbers() {
        assert_eq!(button_number(Button::Left), 1);
        assert_eq!(button_number(Button::Middle), 2);
        assert_eq!(button_number(Button::Right), 3);
        assert_eq!(button_number(Button::Back), 8);
        assert_eq!(button_number(Button::Forward), 9);
    }

    #[test]
    fn clicks_choose_the_press_type_and_a_release_holds_its_button() {
        let mut clock = Clock::default();
        let mut press = |clicks| {
            describe_pointer(
                pointer(
                    Pointer::Down {
                        button: Button::Left,
                        clicks,
                    },
                    0,
                    0,
                    Buttons::default(),
                ),
                1.0,
                &mut clock,
                1000,
            )
            .kind
        };
        assert_eq!(
            press(1),
            PointerKind::Press {
                button: 1,
                press: Press::Single
            }
        );
        assert_eq!(
            press(2),
            PointerKind::Press {
                button: 1,
                press: Press::Double
            }
        );
        assert_eq!(
            press(3),
            PointerKind::Press {
                button: 1,
                press: Press::Triple
            }
        );
        assert_eq!(
            press(4),
            PointerKind::Press {
                button: 1,
                press: Press::Triple
            }
        );
        let release = describe_pointer(
            pointer(
                Pointer::Up {
                    button: Button::Right,
                    clicks: 1,
                },
                0,
                0,
                Buttons::of(&[Button::Right]),
            ),
            1.0,
            &mut clock,
            1000,
        );
        assert_eq!(release.kind, PointerKind::Release { button: 3 });
        assert_eq!(release.state, BUTTON3_MASK);
    }

    const GTK: DoubleClick = DoubleClick {
        time: 400,
        distance: 5,
    };

    #[test]
    fn gtk_defaults_are_400_ms_and_5_pixels() {
        assert_eq!(DoubleClick::default(), GTK);
    }

    #[test]
    fn a_single_click_webkit_would_count_on_is_placed_past_the_double_click_time() {
        let mut clock = Clock::default();
        let at = (100.0, 100.0);
        assert_eq!(clock.press(1000, 1, 1, at, GTK), 1000);
        assert_eq!(clock.press(1100, 1, 1, (104.9, 96.0), GTK), 1401);
        assert_eq!(clock.tick(1200), 1401);
        assert_eq!(clock.press(1500, 2, 1, at, GTK), 1500);
        assert_eq!(clock.press(3000, 1, 1, at, GTK), 3000);
        assert_eq!(clock.tick(3100), 3100);
    }

    #[test]
    fn a_single_click_webkit_would_not_count_on_keeps_its_time() {
        let mut clock = Clock::default();
        assert_eq!(clock.press(1000, 1, 1, (100.0, 100.0), GTK), 1000);
        assert_eq!(clock.press(1050, 1, 3, (100.0, 100.0), GTK), 1050);
        assert_eq!(clock.press(1100, 1, 1, (100.0, 100.0), GTK), 1100);
        assert_eq!(clock.press(1150, 1, 1, (105.0, 100.0), GTK), 1150);
        assert_eq!(clock.press(1200, 1, 1, (105.0, 95.0), GTK), 1200);
        assert_eq!(clock.press(1250, 1, 1, (109.9, 95.5), GTK), 1601);
        let wide = DoubleClick {
            time: 400,
            distance: 50,
        };
        assert_eq!(clock.press(1700, 1, 1, (140.0, 95.0), wide), 2002);
        let quick = DoubleClick {
            time: 100,
            distance: 5,
        };
        assert_eq!(clock.press(2152, 1, 1, (140.0, 95.0), quick), 2152);
    }

    #[test]
    fn event_times_wrap_like_x_server_times_and_keep_advancing() {
        let before = u64::from(u32::MAX) - 99;
        let mut clock = Clock::default();
        assert_eq!(clock.tick(before), u32::MAX - 99);
        assert_eq!(clock.tick(before + 100), 0, "the event time wraps");
        assert_eq!(clock.tick(before + 150), 50, "and keeps counting");
        assert_eq!(clock.tick(before + 120), 50, "never earlier");
        let later = before + 150 + (1 << 31) + 7;
        assert_eq!(clock.tick(later), event_time(later));
        assert_eq!(clock.tick(later + 1), event_time(later) + 1);
    }

    #[test]
    fn a_click_pushed_past_the_double_click_time_crosses_the_wrap() {
        let before = u64::from(u32::MAX) - 99;
        let at = (10.0, 10.0);
        let mut clock = Clock::default();
        assert_eq!(clock.press(before, 1, 1, at, GTK), u32::MAX - 99);
        let pushed = clock.press(before + 100, 1, 1, at, GTK);
        assert_eq!(pushed, 301);
        assert!(pushed.wrapping_sub(u32::MAX - 99) > GTK.time);
        assert_eq!(clock.tick(before + 200), 301, "never earlier");
        assert_eq!(clock.tick(before + 1000), 900);
        assert_eq!(clock.press(before + 1100, 1, 1, at, GTK), 1000);
        assert_eq!(clock.press(before + 1150, 1, 1, at, GTK), 1401);
    }

    fn stamp(time: u32, keyval: u32) -> KeyStamp {
        KeyStamp {
            time,
            keycode: 38,
            keyval,
            state: 0,
        }
    }

    #[test]
    fn a_sent_press_is_recognised_once_and_older_ones_go_with_it() {
        let mut sent = SentKeys::default();
        sent.record(stamp(10, 0x61));
        sent.record(stamp(20, 0xFFC2));
        sent.record(stamp(30, 0x71));
        assert!(!sent.take(&stamp(20, 0x61)), "another keyval");
        assert!(
            !sent.take(&KeyStamp {
                state: 4,
                ..stamp(20, 0xFFC2)
            }),
            "another state"
        );
        assert!(sent.take(&stamp(20, 0xFFC2)));
        assert!(!sent.take(&stamp(20, 0xFFC2)), "taken once");
        assert!(!sent.take(&stamp(10, 0x61)), "answered before the match");
        assert_eq!(sent.len(), 1);
        assert!(sent.take(&stamp(30, 0x71)));
        assert_eq!(sent.len(), 0);
    }

    #[test]
    fn the_sent_record_keeps_presses_of_any_age_up_to_its_limit() {
        let mut sent = SentKeys::default();
        sent.record(stamp(u32::MAX - 5, 1));
        sent.record(stamp(3_600_000, 2));
        assert!(sent.take(&stamp(u32::MAX - 5, 1)), "an old press");
        assert!(sent.take(&stamp(3_600_000, 2)));
        let mut sent = SentKeys::default();
        for n in 0..=SENT_LIMIT as u32 {
            sent.record(stamp(n, n));
        }
        assert_eq!(sent.len(), SENT_LIMIT);
        assert!(!sent.take(&stamp(0, 0)), "the oldest made room");
        assert!(sent.take(&stamp(1, 1)));
        assert_eq!(sent.len(), SENT_LIMIT - 1);
        assert!(sent.take(&stamp(SENT_LIMIT as u32, SENT_LIMIT as u32)));
        assert_eq!(sent.len(), 0, "a hand-back forgets every press before it");
    }

    #[test]
    fn a_key_stamp_has_the_fields_webkit_keeps() {
        let control = Modifiers {
            control: true,
            ..none()
        };
        let q = gdk_key(0x51, 0x10, true, None, control);
        assert_eq!(
            q.stamp(),
            KeyStamp {
                time: 5,
                keycode: 24,
                keyval: 0x71,
                state: CONTROL_MASK
            }
        );
    }

    #[test]
    fn the_wheel_becomes_smooth_deltas_with_gdk_signs() {
        let mut clock = Clock::default();
        let up = describe_pointer(
            pointer(Pointer::Wheel { dx: 0, dy: 120 }, 0, 0, Buttons::default()),
            1.0,
            &mut clock,
            1,
        );
        assert_eq!(up.kind, PointerKind::Scroll { dx: 0.0, dy: -1.0 });
        let down_right = describe_pointer(
            pointer(
                Pointer::Wheel { dx: 60, dy: -240 },
                0,
                0,
                Buttons::default(),
            ),
            1.0,
            &mut clock,
            1,
        );
        assert_eq!(down_right.kind, PointerKind::Scroll { dx: 0.5, dy: 2.0 });
    }

    fn gdk_key(vk: u32, scan: u32, down: bool, text: Option<&str>, modifiers: Modifiers) -> GdkKey {
        let action = Action::Key(Key {
            vk,
            scan,
            down,
            repeat: false,
            text: text.map(String::from),
            modifiers,
        });
        match describe(
            action,
            1.0,
            &mut Clock::default(),
            5,
            DoubleClick::default(),
        ) {
            GdkInput::Key(key) => key,
            GdkInput::Pointer(_) => panic!("a pointer"),
        }
    }

    #[test]
    fn letters_take_their_text_and_keycode() {
        let a = gdk_key(0x41, 0x1E, true, Some("a"), none());
        assert_eq!((a.keyval, a.keycode, a.press), (0x61, 38, true));
        assert_eq!(a.string, "a");
        assert!(!a.is_modifier);
        let shifted = Modifiers {
            shift: true,
            ..none()
        };
        let b = gdk_key(0x42, 0x30, true, Some("B"), shifted);
        assert_eq!((b.keyval, b.keycode, b.state), (0x42, 56, SHIFT_MASK));
        let sheen = gdk_key(0x41, 0x1E, true, Some("ش"), none());
        assert_eq!(sheen.keyval, 0x0100_0634);
        assert_eq!(sheen.keycode, 38);
        assert_eq!(char_keyval('é'), 0xE9);
    }

    #[test]
    fn keys_without_text_fall_back_to_the_us_layout() {
        let control = Modifiers {
            control: true,
            ..none()
        };
        let select_all = gdk_key(0x41, 0x1E, true, None, control);
        assert_eq!((select_all.keyval, select_all.state), (0x61, CONTROL_MASK));
        assert_eq!(select_all.string, "");
        let shifted = Modifiers {
            shift: true,
            ..none()
        };
        assert_eq!(keyval(0x31, 0x02, None, &shifted), u32::from('!'));
        assert_eq!(keyval(0xBA, 0x27, None, &none()), u32::from(';'));
        assert_eq!(keyval(0xFF, 0, None, &none()), VOID_SYMBOL);
    }

    #[test]
    fn named_keys_ignore_their_text() {
        assert_eq!(keyval(0x0D, 0x1C, Some("\r"), &none()), 0xFF0D);
        assert_eq!(keyval(0x0D, 0xE01C, Some("\r"), &none()), 0xFF8D);
        assert_eq!(keyval(0x08, 0x0E, None, &none()), 0xFF08);
        assert_eq!(keyval(0x09, 0x0F, Some("\t"), &none()), 0xFF09);
        let shifted = Modifiers {
            shift: true,
            ..none()
        };
        assert_eq!(keyval(0x09, 0x0F, None, &shifted), 0xFE20);
        assert_eq!(keyval(0x25, 0xE04B, None, &none()), 0xFF51);
        assert_eq!(keyval(0x70, 0x3B, None, &none()), 0xFFBE);
        assert_eq!(keyval(0x7B, 0x58, None, &none()), 0xFFC9);
        assert_eq!(keyval(0x2E, 0xE053, None, &none()), 0xFFFF);
        assert_eq!(keyval(0x20, 0x39, Some(" "), &none()), 0x20);
    }

    #[test]
    fn keypad_keys_follow_their_scan_codes() {
        assert_eq!(keyval(0x67, 0x47, Some("7"), &none()), 0xFFB7);
        assert_eq!(keyval(0x24, 0x47, None, &none()), 0xFF95);
        assert_eq!(keyval(0x24, 0xE047, None, &none()), 0xFF50);
        assert_eq!(keyval(0x25, 0x4B, None, &none()), 0xFF96);
        assert_eq!(keyval(0x6B, 0x4E, Some("+"), &none()), 0xFFAB);
        assert_eq!(keyval(0x6F, 0xE035, Some("/"), &none()), 0xFFAF);
    }

    #[test]
    fn modifier_keys_have_sides_and_are_modifiers() {
        for (vk, scan, keyval_expected) in [
            (0xA0, 0x2A, 0xFFE1),
            (0xA1, 0x36, 0xFFE2),
            (0x10, 0x36, 0xFFE2),
            (0xA2, 0x1D, 0xFFE3),
            (0x11, 0xE01D, 0xFFE4),
            (0xA4, 0x38, 0xFFE9),
            (0x12, 0xE038, 0xFFEA),
            (0x5B, 0xE05B, 0xFFEB),
            (0x5C, 0xE05C, 0xFFEC),
        ] {
            let key = gdk_key(vk, scan, true, None, none());
            assert_eq!(key.keyval, keyval_expected, "{vk:#x}");
            assert!(key.is_modifier, "{vk:#x}");
        }
        assert!(gdk_key(0x14, 0x3A, true, None, none()).is_modifier);
        assert!(!gdk_key(0x0D, 0x1C, true, None, none()).is_modifier);
    }

    #[test]
    fn keycodes_are_evdev_plus_eight() {
        for (scan, keycode) in [
            (0x1E, 38),
            (0x02, 10),
            (0x0C, 20),
            (0x1C, 36),
            (0x47, 79),
            (0xE04D, 114),
            (0xE01D, 105),
            (0xE045, 77),
            (0x45, 127),
            (0x3B, 67),
            (0x58, 96),
            (0xE05B, 133),
            (0x64, 191),
            (0x56, 94),
            (0x73, 97),
            (0xE01C, 104),
        ] {
            assert_eq!(hardware_keycode(scan), keycode, "{scan:#x}");
        }
        assert_eq!(hardware_keycode(0), 0);
        assert_eq!(hardware_keycode(0xE0FF), 0);
        assert_eq!(hardware_keycode(0x1_0000), 0);
    }

    #[test]
    fn a_release_keeps_its_press_keyval() {
        let press = gdk_key(0x41, 0x1E, true, Some("ش"), none());
        let release = gdk_key(0x41, 0x1E, false, Some("ش"), none());
        assert_eq!(press.keyval, release.keyval);
        assert!(!release.press);
    }
}
