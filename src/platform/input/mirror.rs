use std::collections::HashMap;

use as_wallpaper::{InputEvent, Modifiers, MouseButton};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Button {
    Left,
    Middle,
    Right,
    Back,
    Forward,
}

impl Button {
    #[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
    const ALL: [Button; 5] = [
        Button::Left,
        Button::Middle,
        Button::Right,
        Button::Back,
        Button::Forward,
    ];

    fn from_core(button: &MouseButton) -> Option<Self> {
        match button {
            MouseButton::Left => Some(Self::Left),
            MouseButton::Middle => Some(Self::Middle),
            MouseButton::Right => Some(Self::Right),
            MouseButton::Back => Some(Self::Back),
            MouseButton::Forward => Some(Self::Forward),
            _ => None,
        }
    }

    const fn bit(self) -> u8 {
        match self {
            Self::Left => 1,
            Self::Middle => 2,
            Self::Right => 4,
            Self::Back => 8,
            Self::Forward => 16,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Buttons(u8);

impl Buttons {
    pub fn contains(self, button: Button) -> bool {
        self.0 & button.bit() != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
    pub fn first(self) -> Option<Button> {
        Button::ALL
            .into_iter()
            .find(|button| self.contains(*button))
    }

    fn with(self, button: Button) -> Self {
        Self(self.0 | button.bit())
    }

    fn without(self, button: Button) -> Self {
        Self(self.0 & !button.bit())
    }

    #[cfg(test)]
    pub fn of(buttons: &[Button]) -> Self {
        buttons
            .iter()
            .fold(Self::default(), |set, button| set.with(*button))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pointer {
    Enter,
    Move,
    Down {
        button: Button,
        clicks: u32,
    },
    Up {
        button: Button,
        clicks: u32,
    },
    /// Deltas in the core's wheel units (120 a notch): positive `dy` is away from the user, positive `dx` to
    /// the right.
    Wheel {
        dx: i32,
        dy: i32,
    },
    Leave,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Key {
    pub vk: u32,
    pub scan: u32,
    pub down: bool,
    pub repeat: bool,
    pub text: Option<String>,
    pub modifiers: Modifiers,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Action {
    Pointer {
        kind: Pointer,
        x: i32,
        y: i32,
        modifiers: Modifiers,
        held: Buttons,
    },
    Key(Key),
}

impl Action {
    pub fn is_plain_move(&self) -> bool {
        matches!(self, Action::Pointer { kind: Pointer::Move, held, .. } if held.is_empty())
    }

    pub fn is_droppable(&self) -> bool {
        matches!(
            self,
            Action::Pointer {
                kind: Pointer::Move | Pointer::Wheel { .. },
                ..
            }
        )
    }
}

pub(crate) fn typed(text: Option<&str>) -> Option<&str> {
    text.filter(|t| !t.is_empty() && t.chars().all(|c| c == '\r' || c == '\t' || !c.is_control()))
}

pub(crate) fn us_char(vk: u32, shift: bool) -> Option<char> {
    let pick = |plain: char, shifted: char| Some(if shift { shifted } else { plain });
    match vk {
        0x30..=0x39 => {
            let digit = char::from_u32(vk)?;
            if shift {
                ")!@#$%^&*(".chars().nth((vk - 0x30) as usize)
            } else {
                Some(digit)
            }
        }
        0x41..=0x5A => {
            let letter = char::from_u32(vk)?;
            Some(if shift {
                letter
            } else {
                letter.to_ascii_lowercase()
            })
        }
        0xBA => pick(';', ':'),
        0xBB => pick('=', '+'),
        0xBC => pick(',', '<'),
        0xBD => pick('-', '_'),
        0xBE => pick('.', '>'),
        0xBF => pick('/', '?'),
        0xC0 => pick('`', '~'),
        0xDB => pick('[', '{'),
        0xDC => pick('\\', '|'),
        0xDD => pick(']', '}'),
        0xDE => pick('\'', '"'),
        0xE2 => pick('<', '>'),
        _ => None,
    }
}

#[derive(Debug, Default)]
pub(crate) struct Mirror {
    inside: bool,
    held: Buttons,
    last: (i32, i32),
    typed: HashMap<u32, String>,
}

impl Mirror {
    pub fn map(&mut self, event: &InputEvent) -> Vec<Action> {
        let mut actions = Vec::new();
        match event {
            InputEvent::MouseMove { x, y, modifiers } => {
                self.pointer(&mut actions, Pointer::Move, *x, *y, *modifiers);
            }
            InputEvent::MouseDown {
                x,
                y,
                button,
                click_count,
                modifiers,
            } => {
                if let Some(button) = Button::from_core(button) {
                    let kind = Pointer::Down {
                        button,
                        clicks: (*click_count).max(1),
                    };
                    self.pointer(&mut actions, kind, *x, *y, *modifiers);
                    self.held = self.held.with(button);
                }
            }
            InputEvent::MouseUp {
                x,
                y,
                button,
                click_count,
                modifiers,
            } => {
                if let Some(button) = Button::from_core(button) {
                    let kind = Pointer::Up {
                        button,
                        clicks: (*click_count).max(1),
                    };
                    self.pointer(&mut actions, kind, *x, *y, *modifiers);
                    self.held = self.held.without(button);
                }
            }
            InputEvent::Wheel {
                x,
                y,
                delta_x,
                delta_y,
                modifiers,
            } => {
                let kind = Pointer::Wheel {
                    dx: *delta_x,
                    dy: *delta_y,
                };
                self.pointer(&mut actions, kind, *x, *y, *modifiers);
            }
            InputEvent::MouseLeave => {
                if self.inside {
                    actions.push(Action::Pointer {
                        kind: Pointer::Leave,
                        x: self.last.0,
                        y: self.last.1,
                        modifiers: Modifiers::default(),
                        held: self.held,
                    });
                }
                self.inside = false;
                self.held = Buttons::default();
            }
            InputEvent::Key {
                vk,
                scan,
                down,
                repeat,
                text,
                modifiers,
            } => {
                let text = if *down {
                    let text = typed(text.as_deref()).map(String::from);
                    match &text {
                        Some(t) => {
                            self.typed.insert(*vk, t.clone());
                        }
                        None => {
                            self.typed.remove(vk);
                        }
                    }
                    text
                } else {
                    self.typed.remove(vk)
                };
                actions.push(Action::Key(Key {
                    vk: *vk,
                    scan: *scan,
                    down: *down,
                    repeat: *repeat,
                    text,
                    modifiers: *modifiers,
                }));
            }
            _ => {}
        }
        actions
    }

    fn pointer(
        &mut self,
        actions: &mut Vec<Action>,
        kind: Pointer,
        x: i32,
        y: i32,
        modifiers: Modifiers,
    ) {
        if !self.inside {
            self.inside = true;
            actions.push(Action::Pointer {
                kind: Pointer::Enter,
                x,
                y,
                modifiers,
                held: self.held,
            });
        }
        self.last = (x, y);
        actions.push(Action::Pointer {
            kind,
            x,
            y,
            modifiers,
            held: self.held,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> Modifiers {
        Modifiers::default()
    }

    fn kinds(actions: &[Action]) -> Vec<Pointer> {
        actions
            .iter()
            .filter_map(|action| match action {
                Action::Pointer { kind, .. } => Some(*kind),
                Action::Key(_) => None,
            })
            .collect()
    }

    fn mv(x: i32, y: i32) -> InputEvent {
        InputEvent::MouseMove {
            x,
            y,
            modifiers: none(),
        }
    }

    fn down(button: MouseButton, clicks: u32) -> InputEvent {
        InputEvent::MouseDown {
            x: 5,
            y: 6,
            button,
            click_count: clicks,
            modifiers: none(),
        }
    }

    fn up(button: MouseButton, clicks: u32) -> InputEvent {
        InputEvent::MouseUp {
            x: 5,
            y: 6,
            button,
            click_count: clicks,
            modifiers: none(),
        }
    }

    #[test]
    fn the_first_pointer_event_enters_first() {
        let mut mirror = Mirror::default();
        assert_eq!(
            kinds(&mirror.map(&mv(1, 2))),
            [Pointer::Enter, Pointer::Move]
        );
        assert_eq!(kinds(&mirror.map(&mv(3, 4))), [Pointer::Move]);
        let wheel = InputEvent::Wheel {
            x: 3,
            y: 4,
            delta_x: 0,
            delta_y: 120,
            modifiers: none(),
        };
        assert_eq!(
            kinds(&mirror.map(&wheel)),
            [Pointer::Wheel { dx: 0, dy: 120 }]
        );
    }

    #[test]
    fn a_leave_happens_at_the_last_position_and_once() {
        let mut mirror = Mirror::default();
        assert!(
            mirror.map(&InputEvent::MouseLeave).is_empty(),
            "never entered"
        );
        mirror.map(&mv(10, 20));
        mirror.map(&down(MouseButton::Left, 1));
        let leave = mirror.map(&InputEvent::MouseLeave);
        assert_eq!(
            leave,
            [Action::Pointer {
                kind: Pointer::Leave,
                x: 5,
                y: 6,
                modifiers: none(),
                held: Buttons::of(&[Button::Left]),
            }]
        );
        assert!(mirror.map(&InputEvent::MouseLeave).is_empty());
        let again = mirror.map(&mv(1, 1));
        assert_eq!(kinds(&again), [Pointer::Enter, Pointer::Move]);
        assert!(matches!(again[1], Action::Pointer { held, .. } if held.is_empty()));
    }

    #[test]
    fn held_buttons_are_those_before_each_action() {
        let mut mirror = Mirror::default();
        mirror.map(&mv(0, 0));
        let press = mirror.map(&down(MouseButton::Left, 1));
        assert!(matches!(press[0], Action::Pointer { held, .. } if held.is_empty()));
        let drag = mirror.map(&mv(9, 9));
        assert!(
            matches!(drag[0], Action::Pointer { held, .. } if held == Buttons::of(&[Button::Left]))
        );
        assert!(!drag[0].is_plain_move(), "a drag is never coalesced away");
        assert!(drag[0].is_droppable());
        mirror.map(&down(MouseButton::Right, 1));
        let release = mirror.map(&up(MouseButton::Left, 1));
        assert!(matches!(
            release[0],
            Action::Pointer { held, .. } if held == Buttons::of(&[Button::Left, Button::Right])
        ));
        let after = mirror.map(&mv(9, 9));
        assert!(
            matches!(after[0], Action::Pointer { held, .. } if held == Buttons::of(&[Button::Right]))
        );
    }

    #[test]
    fn click_counts_pass_through_and_zero_is_one() {
        let mut mirror = Mirror::default();
        mirror.map(&mv(0, 0));
        assert_eq!(
            kinds(&mirror.map(&down(MouseButton::Left, 2))),
            [Pointer::Down {
                button: Button::Left,
                clicks: 2
            }]
        );
        assert_eq!(
            kinds(&mirror.map(&up(MouseButton::Left, 0))),
            [Pointer::Up {
                button: Button::Left,
                clicks: 1
            }]
        );
    }

    #[test]
    fn first_held_button_follows_a_fixed_order() {
        assert_eq!(Buttons::default().first(), None);
        assert_eq!(
            Buttons::of(&[Button::Forward, Button::Right]).first(),
            Some(Button::Right)
        );
        assert_eq!(
            Buttons::of(&[Button::Middle, Button::Left]).first(),
            Some(Button::Left)
        );
    }

    fn key(vk: u32, down: bool, text: Option<&str>) -> InputEvent {
        InputEvent::Key {
            vk,
            scan: 0x1E,
            down,
            repeat: false,
            text: text.map(String::from),
            modifiers: none(),
        }
    }

    fn key_text(actions: &[Action]) -> Option<String> {
        match &actions[0] {
            Action::Key(key) => key.text.clone(),
            Action::Pointer { .. } => panic!("not a key"),
        }
    }

    #[test]
    fn a_release_carries_the_text_its_press_typed() {
        let mut mirror = Mirror::default();
        assert_eq!(
            key_text(&mirror.map(&key(0x41, true, Some("ش")))).as_deref(),
            Some("ش")
        );
        assert_eq!(
            key_text(&mirror.map(&key(0x41, false, None))).as_deref(),
            Some("ش")
        );
        assert_eq!(key_text(&mirror.map(&key(0x41, false, None))), None);
    }

    #[test]
    fn control_characters_are_not_text() {
        let mut mirror = Mirror::default();
        assert_eq!(key_text(&mirror.map(&key(0x41, true, Some("\u{1}")))), None);
        assert_eq!(key_text(&mirror.map(&key(0x41, false, None))), None);
        assert_eq!(
            key_text(&mirror.map(&key(0x0D, true, Some("\r")))).as_deref(),
            Some("\r")
        );
        assert_eq!(typed(Some("")), None);
        assert_eq!(typed(Some("\u{8}")), None);
        assert_eq!(typed(Some("\t")), Some("\t"));
    }

    #[test]
    fn keys_do_not_enter() {
        let mut mirror = Mirror::default();
        let actions = mirror.map(&key(0x41, true, Some("a")));
        assert_eq!(actions.len(), 1);
        assert!(!actions[0].is_droppable() && !actions[0].is_plain_move());
    }
}
