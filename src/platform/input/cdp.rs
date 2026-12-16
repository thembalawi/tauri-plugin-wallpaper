use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use as_wallpaper::{InputEvent, Modifiers, MouseButton};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager, Runtime};
use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
use windows_core::HSTRING;

use super::Input;

const MOUSE: &str = "Input.dispatchMouseEvent";
const KEY: &str = "Input.dispatchKeyEvent";

/// Wheel units per notch in the core; CSS pixels per notch in CDP.
const WHEEL_NOTCH: f64 = 120.0;
const WHEEL_PIXELS: f64 = 100.0;

const LANE_LIMIT: usize = 256;
/// A lane busy this long without a completion is restarted: its webview never ran the call.
const STALL: Duration = Duration::from_secs(2);

/// Every lane drains under its own generation, so a completion handler of a forgotten lane never matches the
/// drain of a lane recreated for the same handle.
static GENERATION: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CdpCall {
    pub method: &'static str,
    pub params: Value,
}

impl CdpCall {
    fn is_move(&self) -> bool {
        self.method == MOUSE
            && self.params["type"] == "mouseMoved"
            && self.params["buttons"] == 0
            && self.params["x"].as_f64().is_some_and(|x| x >= 0.0)
    }

    /// The move to (-1, -1) that `MouseLeave` becomes: it ends `:hover` and must arrive.
    fn is_leave(&self) -> bool {
        self.method == MOUSE
            && self.params["type"] == "mouseMoved"
            && self.params["buttons"] == 0
            && self.params["x"].as_f64() == Some(-1.0)
            && self.params["y"].as_f64() == Some(-1.0)
    }

    fn is_droppable(&self) -> bool {
        self.method == MOUSE
            && ((self.params["type"] == "mouseMoved" && !self.is_leave())
                || self.params["type"] == "mouseWheel")
    }
}

/// CDP modifier bitmask: Alt=1, Ctrl=2, Meta=4, Shift=8.
pub(crate) fn modifier_bits(modifiers: &Modifiers) -> u32 {
    (modifiers.alt as u32)
        | ((modifiers.control as u32) << 1)
        | ((modifiers.meta as u32) << 2)
        | ((modifiers.shift as u32) << 3)
}

fn button(button: &MouseButton) -> Option<(&'static str, u32)> {
    match button {
        MouseButton::Left => Some(("left", 1)),
        MouseButton::Right => Some(("right", 2)),
        MouseButton::Middle => Some(("middle", 4)),
        MouseButton::Back => Some(("back", 8)),
        MouseButton::Forward => Some(("forward", 16)),
        _ => None,
    }
}

fn held_name(buttons: u32) -> &'static str {
    [
        (1, "left"),
        (2, "right"),
        (4, "middle"),
        (8, "back"),
        (16, "forward"),
    ]
    .iter()
    .find(|(bit, _)| buttons & bit != 0)
    .map(|(_, name)| *name)
    .unwrap_or("none")
}

/// Control characters (Backspace, Escape, the Ctrl+letter codes) are not text; Enter and Tab are.
fn typed(text: Option<&str>) -> Option<&str> {
    text.filter(|t| {
        !t.is_empty()
            && t.chars()
                .all(|c| c == '\r' || c == '\t' || !(c.is_control()))
    })
}

/// Enter is "Enter" although it types "\\r".
fn named_key(vk: u32) -> Option<String> {
    let name = match vk {
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0D => "Enter",
        0x10 | 0xA0 | 0xA1 => "Shift",
        0x11 | 0xA2 | 0xA3 => "Control",
        0x12 | 0xA4 | 0xA5 => "Alt",
        0x13 => "Pause",
        0x14 => "CapsLock",
        0x1B => "Escape",
        0x21 => "PageUp",
        0x22 => "PageDown",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "ArrowLeft",
        0x26 => "ArrowUp",
        0x27 => "ArrowRight",
        0x28 => "ArrowDown",
        0x2C => "PrintScreen",
        0x2D => "Insert",
        0x2E => "Delete",
        0x5B | 0x5C => "Meta",
        0x5D => "ContextMenu",
        0x90 => "NumLock",
        0x91 => "ScrollLock",
        0x70..=0x87 => return Some(format!("F{}", vk - 0x6F)),
        _ => return None,
    };
    Some(name.to_string())
}

fn printable_key(vk: u32, shift: bool) -> Option<String> {
    match vk {
        0x20 => Some(" ".to_string()),
        0x30..=0x39 | 0x60..=0x69 => {
            char::from_u32(if vk >= 0x60 { vk - 0x30 } else { vk }).map(String::from)
        }
        0x41..=0x5A => {
            let letter = char::from_u32(vk)?;
            Some(if shift {
                letter.to_string()
            } else {
                letter.to_ascii_lowercase().to_string()
            })
        }
        _ => None,
    }
}

/// `location`: 0 standard, 1 left, 2 right, 3 numpad. The core sets 0xE000 on extended scan codes.
fn dom_code(scan: u32) -> Option<(&'static str, u32)> {
    let code = match scan {
        0x0001 => "Escape",
        0x0002 => "Digit1",
        0x0003 => "Digit2",
        0x0004 => "Digit3",
        0x0005 => "Digit4",
        0x0006 => "Digit5",
        0x0007 => "Digit6",
        0x0008 => "Digit7",
        0x0009 => "Digit8",
        0x000A => "Digit9",
        0x000B => "Digit0",
        0x000C => "Minus",
        0x000D => "Equal",
        0x000E => "Backspace",
        0x000F => "Tab",
        0x0010 => "KeyQ",
        0x0011 => "KeyW",
        0x0012 => "KeyE",
        0x0013 => "KeyR",
        0x0014 => "KeyT",
        0x0015 => "KeyY",
        0x0016 => "KeyU",
        0x0017 => "KeyI",
        0x0018 => "KeyO",
        0x0019 => "KeyP",
        0x001A => "BracketLeft",
        0x001B => "BracketRight",
        0x001C => "Enter",
        0x001D => return Some(("ControlLeft", 1)),
        0x001E => "KeyA",
        0x001F => "KeyS",
        0x0020 => "KeyD",
        0x0021 => "KeyF",
        0x0022 => "KeyG",
        0x0023 => "KeyH",
        0x0024 => "KeyJ",
        0x0025 => "KeyK",
        0x0026 => "KeyL",
        0x0027 => "Semicolon",
        0x0028 => "Quote",
        0x0029 => "Backquote",
        0x002A => return Some(("ShiftLeft", 1)),
        0x002B => "Backslash",
        0x002C => "KeyZ",
        0x002D => "KeyX",
        0x002E => "KeyC",
        0x002F => "KeyV",
        0x0030 => "KeyB",
        0x0031 => "KeyN",
        0x0032 => "KeyM",
        0x0033 => "Comma",
        0x0034 => "Period",
        0x0035 => "Slash",
        0x0036 => return Some(("ShiftRight", 2)),
        0x0037 => return Some(("NumpadMultiply", 3)),
        0x0038 => return Some(("AltLeft", 1)),
        0x0039 => "Space",
        0x003A => "CapsLock",
        0x003B => "F1",
        0x003C => "F2",
        0x003D => "F3",
        0x003E => "F4",
        0x003F => "F5",
        0x0040 => "F6",
        0x0041 => "F7",
        0x0042 => "F8",
        0x0043 => "F9",
        0x0044 => "F10",
        0x0045 => "Pause",
        0x0046 => "ScrollLock",
        0x0047 => return Some(("Numpad7", 3)),
        0x0048 => return Some(("Numpad8", 3)),
        0x0049 => return Some(("Numpad9", 3)),
        0x004A => return Some(("NumpadSubtract", 3)),
        0x004B => return Some(("Numpad4", 3)),
        0x004C => return Some(("Numpad5", 3)),
        0x004D => return Some(("Numpad6", 3)),
        0x004E => return Some(("NumpadAdd", 3)),
        0x004F => return Some(("Numpad1", 3)),
        0x0050 => return Some(("Numpad2", 3)),
        0x0051 => return Some(("Numpad3", 3)),
        0x0052 => return Some(("Numpad0", 3)),
        0x0053 => return Some(("NumpadDecimal", 3)),
        0x0056 => "IntlBackslash",
        0x0057 => "F11",
        0x0058 => "F12",
        0x0059 => return Some(("NumpadEqual", 3)),
        0x0070 => "KanaMode",
        0x0073 => "IntlRo",
        0x0079 => "Convert",
        0x007B => "NonConvert",
        0x007D => "IntlYen",
        0x007E => return Some(("NumpadComma", 3)),
        0xE01C => return Some(("NumpadEnter", 3)),
        0xE01D => return Some(("ControlRight", 2)),
        0xE035 => return Some(("NumpadDivide", 3)),
        0xE037 => "PrintScreen",
        0xE038 => return Some(("AltRight", 2)),
        0xE045 => "NumLock",
        0xE047 => "Home",
        0xE048 => "ArrowUp",
        0xE049 => "PageUp",
        0xE04B => "ArrowLeft",
        0xE04D => "ArrowRight",
        0xE04F => "End",
        0xE050 => "ArrowDown",
        0xE051 => "PageDown",
        0xE052 => "Insert",
        0xE053 => "Delete",
        0xE05B => return Some(("MetaLeft", 1)),
        0xE05C => return Some(("MetaRight", 2)),
        0xE05D => "ContextMenu",
        _ => return None,
    };
    Some((code, 0))
}

#[derive(Debug, Default)]
pub(crate) struct Mapper {
    buttons: u32,
    typed: HashMap<u32, String>,
}

impl Mapper {
    pub fn map(&mut self, event: &InputEvent, scale: f64) -> Option<CdpCall> {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let css = |v: i32| f64::from(v) / scale;
        let mouse = |params: Value| CdpCall {
            method: MOUSE,
            params,
        };
        match event {
            InputEvent::MouseMove { x, y, modifiers } => Some(mouse(json!({
                "type": "mouseMoved",
                "x": css(*x),
                "y": css(*y),
                "modifiers": modifier_bits(modifiers),
                "button": held_name(self.buttons),
                "buttons": self.buttons,
                "clickCount": 0,
            }))),
            InputEvent::MouseDown {
                x,
                y,
                button: pressed,
                click_count,
                modifiers,
            } => {
                let (name, bit) = button(pressed)?;
                self.buttons |= bit;
                Some(mouse(json!({
                    "type": "mousePressed",
                    "x": css(*x),
                    "y": css(*y),
                    "modifiers": modifier_bits(modifiers),
                    "button": name,
                    "buttons": self.buttons,
                    "clickCount": click_count,
                })))
            }
            InputEvent::MouseUp {
                x,
                y,
                button: released,
                click_count,
                modifiers,
            } => {
                let (name, bit) = button(released)?;
                self.buttons &= !bit;
                Some(mouse(json!({
                    "type": "mouseReleased",
                    "x": css(*x),
                    "y": css(*y),
                    "modifiers": modifier_bits(modifiers),
                    "button": name,
                    "buttons": self.buttons,
                    "clickCount": click_count,
                })))
            }
            InputEvent::Wheel {
                x,
                y,
                delta_x,
                delta_y,
                modifiers,
            } => Some(mouse(json!({
                "type": "mouseWheel",
                "x": css(*x),
                "y": css(*y),
                "modifiers": modifier_bits(modifiers),
                "button": "none",
                "buttons": self.buttons,
                // Core: positive delta_y is away from the user. CDP: positive deltaY scrolls down.
                "deltaX": f64::from(*delta_x) * WHEEL_PIXELS / WHEEL_NOTCH,
                "deltaY": -f64::from(*delta_y) * WHEEL_PIXELS / WHEEL_NOTCH,
            }))),
            InputEvent::MouseLeave => {
                self.buttons = 0;
                Some(mouse(json!({
                    "type": "mouseMoved",
                    "x": -1,
                    "y": -1,
                    "modifiers": 0,
                    "button": "none",
                    "buttons": 0,
                    "clickCount": 0,
                })))
            }
            InputEvent::Key {
                vk,
                scan,
                down,
                repeat,
                text,
                modifiers,
            } => {
                let text = typed(text.as_deref());
                let kind = match (down, text) {
                    (true, Some(_)) => "keyDown",
                    (true, None) => "rawKeyDown",
                    (false, _) => "keyUp",
                };
                let mut params = json!({
                    "type": kind,
                    "modifiers": modifier_bits(modifiers),
                    "windowsVirtualKeyCode": vk,
                    "nativeVirtualKeyCode": vk,
                    "autoRepeat": repeat,
                });
                let held = if *down {
                    if let Some(t) = text {
                        self.typed.insert(*vk, t.to_string());
                    }
                    text.map(String::from)
                } else {
                    self.typed.remove(vk)
                };
                let key = named_key(*vk)
                    .or(held)
                    .or_else(|| printable_key(*vk, modifiers.shift));
                if let Some(key) = key {
                    params["key"] = Value::from(key);
                }
                if let Some((code, location)) = dom_code(*scan) {
                    params["code"] = Value::from(code);
                    if location != 0 {
                        params["location"] = Value::from(location);
                    }
                    if location == 3 {
                        params["isKeypad"] = Value::from(true);
                    }
                }
                if let (true, Some(t)) = (down, text) {
                    params["text"] = Value::from(t);
                    params["unmodifiedText"] = Value::from(t);
                }
                Some(CdpCall {
                    method: KEY,
                    params,
                })
            }
            _ => None,
        }
    }
}

#[derive(Debug, Default)]
struct Lane {
    mapper: Mapper,
    queue: VecDeque<CdpCall>,
    busy: Option<Instant>,
    generation: u64,
}

impl Lane {
    fn enqueue(&mut self, call: CdpCall) {
        if call.is_move() && self.queue.back().is_some_and(CdpCall::is_move) {
            self.queue.pop_back();
        }
        if self.queue.len() >= LANE_LIMIT {
            let victim = self
                .queue
                .iter()
                .position(CdpCall::is_move)
                .or_else(|| self.queue.iter().position(CdpCall::is_droppable));
            match victim {
                Some(index) => {
                    self.queue.remove(index);
                }
                None if call.is_droppable() => return,
                None => {}
            }
        }
        self.queue.push_back(call);
    }

    fn claim(&mut self, now: Instant) -> Option<u64> {
        match self.busy {
            Some(since) if now.duration_since(since) < STALL => None,
            _ => {
                self.busy = Some(now);
                self.generation = GENERATION.fetch_add(1, Ordering::Relaxed) + 1;
                Some(self.generation)
            }
        }
    }

    fn next(&mut self, generation: u64) -> Option<CdpCall> {
        if generation != self.generation {
            return None;
        }
        let call = self.queue.pop_front();
        self.busy = call.as_ref().map(|_| Instant::now());
        call
    }
}

#[derive(Debug, Default)]
pub(crate) struct Cdp {
    lanes: Mutex<HashMap<isize, Lane>>,
}

impl Cdp {
    fn lanes(&self) -> std::sync::MutexGuard<'_, HashMap<isize, Lane>> {
        self.lanes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn next(&self, hwnd: isize, generation: u64) -> Option<CdpCall> {
        self.lanes()
            .get_mut(&hwnd)
            .and_then(|lane| lane.next(generation))
    }

    fn idle(&self, hwnd: isize) {
        if let Some(lane) = self.lanes().get_mut(&hwnd) {
            lane.queue.clear();
            lane.busy = None;
        }
    }
}

impl Input for Cdp {
    const DELIVERS: bool = true;

    fn push<R: Runtime>(
        self: &Arc<Self>,
        app: &AppHandle<R>,
        hwnd: isize,
        label: &str,
        event: &InputEvent,
    ) {
        let scale = as_wallpaper::state(hwnd)
            .map(|state| f64::from(state.scale))
            .unwrap_or(1.0);
        let generation = {
            let mut lanes = self.lanes();
            let lane = lanes.entry(hwnd).or_default();
            let Some(call) = lane.mapper.map(event, scale) else {
                return;
            };
            lane.enqueue(call);
            lane.claim(Instant::now())
        };
        let Some(generation) = generation else {
            return;
        };
        let Some(window) = app.get_webview_window(label) else {
            self.forget(hwnd);
            return;
        };
        let input = Arc::clone(self);
        let started = window.with_webview(move |webview| {
            // SAFETY: COM call on the main thread, where with_webview runs.
            match unsafe { webview.controller().CoreWebView2() } {
                Ok(core) => drain(core, input, hwnd, generation),
                Err(_) => input.idle(hwnd),
            }
        });
        if started.is_err() {
            self.idle(hwnd);
        }
    }

    fn clear(&self, hwnd: isize) {
        if let Some(lane) = self.lanes().get_mut(&hwnd) {
            lane.queue.clear();
            lane.mapper = Mapper::default();
        }
    }

    fn forget(&self, hwnd: isize) {
        self.lanes().remove(&hwnd);
    }
}

fn drain(
    core: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2,
    input: Arc<Cdp>,
    hwnd: isize,
    generation: u64,
) {
    while let Some(call) = input.next(hwnd, generation) {
        let next_core = core.clone();
        let next_input = Arc::clone(&input);
        let handler =
            CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_result, _json| {
                drain(next_core, next_input, hwnd, generation);
                Ok(())
            }));
        let method = HSTRING::from(call.method);
        let params = HSTRING::from(call.params.to_string());
        // SAFETY: COM call on the main thread; the handler runs there too.
        let sent = unsafe { core.CallDevToolsProtocolMethod(&method, &params, &handler) };
        if sent.is_ok() {
            return;
        }
        // Refused at once: the handler will not run, so go on with the next call.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> Modifiers {
        Modifiers::default()
    }

    fn map(event: InputEvent, scale: f64) -> CdpCall {
        Mapper::default().map(&event, scale).expect("mapped")
    }

    #[test]
    fn modifiers_use_the_cdp_bits() {
        let all = Modifiers {
            shift: true,
            control: true,
            alt: true,
            meta: true,
        };
        assert_eq!(modifier_bits(&all), 15);
        let ctrl_shift = Modifiers {
            control: true,
            shift: true,
            ..none()
        };
        assert_eq!(modifier_bits(&ctrl_shift), 10);
        assert_eq!(modifier_bits(&none()), 0);
    }

    #[test]
    fn mouse_move_converts_physical_to_css_pixels() {
        let call = map(
            InputEvent::MouseMove {
                x: 300,
                y: 150,
                modifiers: none(),
            },
            1.5,
        );
        assert_eq!(call.method, "Input.dispatchMouseEvent");
        assert_eq!(call.params["type"], "mouseMoved");
        assert_eq!(call.params["x"], 200.0);
        assert_eq!(call.params["y"], 100.0);
        assert_eq!(call.params["button"], "none");
        assert_eq!(call.params["buttons"], 0);
    }

    #[test]
    fn bad_scale_falls_back_to_one() {
        let call = map(
            InputEvent::MouseMove {
                x: 10,
                y: 20,
                modifiers: none(),
            },
            0.0,
        );
        assert_eq!(call.params["x"], 10.0);
    }

    #[test]
    fn buttons_press_release_and_drag() {
        let mut mapper = Mapper::default();
        let down = mapper
            .map(
                &InputEvent::MouseDown {
                    x: 10,
                    y: 10,
                    button: MouseButton::Left,
                    click_count: 2,
                    modifiers: Modifiers {
                        control: true,
                        ..none()
                    },
                },
                1.0,
            )
            .unwrap();
        assert_eq!(down.params["type"], "mousePressed");
        assert_eq!(down.params["button"], "left");
        assert_eq!(down.params["buttons"], 1);
        assert_eq!(down.params["clickCount"], 2);
        assert_eq!(down.params["modifiers"], 2);

        let drag = mapper
            .map(
                &InputEvent::MouseMove {
                    x: 20,
                    y: 10,
                    modifiers: none(),
                },
                1.0,
            )
            .unwrap();
        assert_eq!(drag.params["button"], "left");
        assert_eq!(drag.params["buttons"], 1);
        assert!(!drag.is_move(), "a drag move must not be coalesced away");

        let up = mapper
            .map(
                &InputEvent::MouseUp {
                    x: 20,
                    y: 10,
                    button: MouseButton::Left,
                    click_count: 2,
                    modifiers: none(),
                },
                1.0,
            )
            .unwrap();
        assert_eq!(up.params["type"], "mouseReleased");
        assert_eq!(up.params["buttons"], 0);
        assert_eq!(up.params["clickCount"], 2);
    }

    #[test]
    fn every_button_has_a_name() {
        for (pressed, name) in [
            (MouseButton::Left, "left"),
            (MouseButton::Right, "right"),
            (MouseButton::Middle, "middle"),
            (MouseButton::Back, "back"),
            (MouseButton::Forward, "forward"),
        ] {
            let call = map(
                InputEvent::MouseDown {
                    x: 0,
                    y: 0,
                    button: pressed,
                    click_count: 1,
                    modifiers: none(),
                },
                1.0,
            );
            assert_eq!(call.params["button"], name);
        }
    }

    #[test]
    fn wheel_flips_vertical_sign_and_scales_to_pixels() {
        let up = map(
            InputEvent::Wheel {
                x: 0,
                y: 0,
                delta_x: 0,
                delta_y: 120,
                modifiers: none(),
            },
            1.0,
        );
        assert_eq!(up.params["type"], "mouseWheel");
        assert_eq!(up.params["deltaY"], -100.0);
        assert_eq!(up.params["deltaX"], 0.0);

        let down_right = map(
            InputEvent::Wheel {
                x: 0,
                y: 0,
                delta_x: 60,
                delta_y: -240,
                modifiers: none(),
            },
            1.0,
        );
        assert_eq!(down_right.params["deltaY"], 200.0);
        assert_eq!(down_right.params["deltaX"], 50.0);
    }

    #[test]
    fn mouse_leave_moves_outside_the_viewport() {
        let call = map(InputEvent::MouseLeave, 2.0);
        assert_eq!(call.params["type"], "mouseMoved");
        assert_eq!(call.params["x"], -1);
        assert_eq!(call.params["y"], -1);
        assert!(!call.is_move(), "a leave must survive coalescing");
        assert!(call.is_leave());
        assert!(!call.is_droppable(), "a full lane must keep a leave");
        assert!(!mv(0).is_leave() && mv(0).is_droppable());
    }

    fn key(vk: u32, down: bool, text: Option<&str>, modifiers: Modifiers) -> CdpCall {
        map(
            InputEvent::Key {
                vk,
                scan: 0,
                down,
                repeat: false,
                text: text.map(String::from),
                modifiers,
            },
            1.0,
        )
    }

    #[test]
    fn printable_key_down_carries_text() {
        let call = key(
            0x41,
            true,
            Some("A"),
            Modifiers {
                shift: true,
                ..none()
            },
        );
        assert_eq!(call.method, "Input.dispatchKeyEvent");
        assert_eq!(call.params["type"], "keyDown");
        assert_eq!(call.params["text"], "A");
        assert_eq!(call.params["key"], "A");
        assert_eq!(call.params["windowsVirtualKeyCode"], 0x41);
        assert_eq!(call.params["nativeVirtualKeyCode"], 0x41);
        assert_eq!(call.params["modifiers"], 8);
        assert_eq!(call.params["autoRepeat"], false);
    }

    #[test]
    fn key_without_text_is_raw() {
        let call = key(0x25, true, None, none());
        assert_eq!(call.params["type"], "rawKeyDown");
        assert_eq!(call.params["key"], "ArrowLeft");
        assert!(call.params.get("text").is_none());
    }

    #[test]
    fn control_characters_are_not_text() {
        let backspace = key(0x08, true, Some("\u{8}"), none());
        assert_eq!(backspace.params["type"], "rawKeyDown");
        assert_eq!(backspace.params["key"], "Backspace");

        let select_all = key(
            0x41,
            true,
            Some("\u{1}"),
            Modifiers {
                control: true,
                ..none()
            },
        );
        assert_eq!(select_all.params["type"], "rawKeyDown");
        assert_eq!(select_all.params["key"], "a");
        assert_eq!(select_all.params["modifiers"], 2);

        let enter = key(0x0D, true, Some("\r"), none());
        assert_eq!(enter.params["type"], "keyDown");
        assert_eq!(enter.params["text"], "\r");
    }

    #[test]
    fn key_up_has_no_text() {
        let call = key(0x41, false, None, none());
        assert_eq!(call.params["type"], "keyUp");
        assert_eq!(call.params["key"], "a");
        assert!(call.params.get("text").is_none());
    }

    #[test]
    fn auto_repeat_is_passed_through() {
        let call = map(
            InputEvent::Key {
                vk: 0x20,
                scan: 0x39,
                down: true,
                repeat: true,
                text: Some(" ".into()),
                modifiers: none(),
            },
            1.0,
        );
        assert_eq!(call.params["autoRepeat"], true);
        assert_eq!(call.params["key"], " ");
    }

    #[test]
    fn function_keys_are_named() {
        assert_eq!(named_key(0x70).as_deref(), Some("F1"));
        assert_eq!(named_key(0x7B).as_deref(), Some("F12"));
        assert_eq!(named_key(0x31), None, "digits are text, not names");
        assert_eq!(printable_key(0x31, false).as_deref(), Some("1"));
        assert_eq!(printable_key(0x67, false).as_deref(), Some("7"));
        assert_eq!(named_key(0xFF), None);
        assert_eq!(printable_key(0xFF, false), None);
    }

    #[test]
    fn enter_and_tab_are_named_not_their_text() {
        let enter_down = key(0x0D, true, Some("\r"), none());
        assert_eq!(enter_down.params["type"], "keyDown");
        assert_eq!(enter_down.params["text"], "\r");
        assert_eq!(enter_down.params["key"], "Enter");
        let tab_down = key(0x09, true, Some("\t"), none());
        assert_eq!(tab_down.params["key"], "Tab");
        assert_eq!(tab_down.params["text"], "\t");
        assert_eq!(key(0x0D, false, None, none()).params["key"], "Enter");
        assert_eq!(key(0x09, false, None, none()).params["key"], "Tab");
    }

    fn key_event(vk: u32, scan: u32, down: bool, text: Option<&str>) -> InputEvent {
        InputEvent::Key {
            vk,
            scan,
            down,
            repeat: false,
            text: text.map(String::from),
            modifiers: none(),
        }
    }

    #[test]
    fn key_up_reports_the_text_its_key_down_typed() {
        let mut mapper = Mapper::default();
        let down = mapper
            .map(&key_event(0x41, 0x1E, true, Some("ش")), 1.0)
            .unwrap();
        let up = mapper
            .map(&key_event(0x41, 0x1E, false, None), 1.0)
            .unwrap();
        assert_eq!(down.params["key"], "ش");
        assert_eq!(up.params["key"], "ش");
        assert_eq!(down.params["code"], "KeyA");
        assert_eq!(up.params["code"], "KeyA");
        let again = mapper
            .map(&key_event(0x41, 0x1E, false, None), 1.0)
            .unwrap();
        assert_eq!(again.params["key"], "a");
    }

    fn code_of(vk: u32, scan: u32) -> (Value, Value, Value) {
        let call = map(key_event(vk, scan, true, None), 1.0);
        (
            call.params["code"].clone(),
            call.params.get("location").cloned().unwrap_or(Value::Null),
            call.params.get("isKeypad").cloned().unwrap_or(Value::Null),
        )
    }

    #[test]
    fn wasd_have_their_codes() {
        for (vk, scan, code) in [
            (0x57, 0x11, "KeyW"),
            (0x41, 0x1E, "KeyA"),
            (0x53, 0x1F, "KeyS"),
            (0x44, 0x20, "KeyD"),
        ] {
            let (got, location, _) = code_of(vk, scan);
            assert_eq!(got, code);
            assert!(location.is_null(), "{code} is a standard key");
        }
    }

    #[test]
    fn arrows_use_the_extended_scan_codes() {
        for (vk, scan, code) in [
            (0x25, 0xE04B, "ArrowLeft"),
            (0x26, 0xE048, "ArrowUp"),
            (0x27, 0xE04D, "ArrowRight"),
            (0x28, 0xE050, "ArrowDown"),
        ] {
            let (got, location, keypad) = code_of(vk, scan);
            assert_eq!(got, code);
            assert!(location.is_null() && keypad.is_null());
        }
    }

    #[test]
    fn numpad_keys_have_the_numpad_location() {
        // Numpad 4 with NumLock off arrives as VK_LEFT on the non-extended scan.
        for (vk, scan, code) in [
            (0x64, 0x4B, "Numpad4"),
            (0x25, 0x4B, "Numpad4"),
            (0x6B, 0x4E, "NumpadAdd"),
            (0x0D, 0xE01C, "NumpadEnter"),
            (0x6F, 0xE035, "NumpadDivide"),
        ] {
            let (got, location, keypad) = code_of(vk, scan);
            assert_eq!(got, code);
            assert_eq!(location, 3);
            assert_eq!(keypad, true);
        }
    }

    #[test]
    fn left_and_right_modifiers_differ() {
        for (vk, scan, code, side) in [
            (0xA0, 0x2A, "ShiftLeft", 1),
            (0xA1, 0x36, "ShiftRight", 2),
            (0xA2, 0x1D, "ControlLeft", 1),
            (0xA3, 0xE01D, "ControlRight", 2),
            (0xA4, 0x38, "AltLeft", 1),
            (0xA5, 0xE038, "AltRight", 2),
            (0x5B, 0xE05B, "MetaLeft", 1),
            (0x5C, 0xE05C, "MetaRight", 2),
        ] {
            let (got, location, _) = code_of(vk, scan);
            assert_eq!(got, code);
            assert_eq!(location, side);
        }
    }

    #[test]
    fn unknown_scan_codes_send_no_code() {
        let call = map(key_event(0x41, 0, true, Some("a")), 1.0);
        assert!(call.params.get("code").is_none());
    }

    fn mv(x: i32) -> CdpCall {
        map(
            InputEvent::MouseMove {
                x,
                y: 0,
                modifiers: none(),
            },
            1.0,
        )
    }

    #[test]
    fn waiting_moves_collapse_into_the_newest() {
        let mut lane = Lane::default();
        lane.enqueue(mv(1));
        lane.enqueue(mv(2));
        lane.enqueue(mv(3));
        assert_eq!(lane.queue.len(), 1);
        assert_eq!(lane.queue[0].params["x"], 3.0);

        let click = map(
            InputEvent::MouseDown {
                x: 3,
                y: 0,
                button: MouseButton::Left,
                click_count: 1,
                modifiers: none(),
            },
            1.0,
        );
        lane.enqueue(click);
        lane.enqueue(mv(4));
        lane.enqueue(mv(5));
        assert_eq!(lane.queue.len(), 3, "a move never jumps over a click");
        assert_eq!(lane.queue[2].params["x"], 5.0);
    }

    fn press(x: i32) -> CdpCall {
        map(
            InputEvent::MouseDown {
                x,
                y: 0,
                button: MouseButton::Left,
                click_count: 1,
                modifiers: none(),
            },
            1.0,
        )
    }

    fn wheel() -> CdpCall {
        map(
            InputEvent::Wheel {
                x: 0,
                y: 0,
                delta_x: 0,
                delta_y: 120,
                modifiers: none(),
            },
            1.0,
        )
    }

    #[test]
    fn a_full_lane_drops_the_oldest_move_first() {
        let mut lane = Lane::default();
        lane.enqueue(wheel());
        lane.enqueue(mv(1));
        for vk in 0..(LANE_LIMIT as u32 - 2) {
            lane.enqueue(key(vk, true, None, none()));
        }
        assert_eq!(lane.queue.len(), LANE_LIMIT);
        lane.enqueue(press(5));
        assert_eq!(lane.queue.len(), LANE_LIMIT);
        assert_eq!(
            lane.queue[0].params["type"], "mouseWheel",
            "the move went first"
        );
        lane.enqueue(press(6));
        assert_eq!(lane.queue.len(), LANE_LIMIT);
        assert_eq!(
            lane.queue[0].method, "Input.dispatchKeyEvent",
            "then the wheel step"
        );
    }

    #[test]
    fn a_full_lane_never_drops_presses_or_keys() {
        let mut lane = Lane::default();
        for vk in 0..(LANE_LIMIT as u32) {
            lane.enqueue(key(vk, vk % 2 == 0, None, none()));
        }
        lane.enqueue(mv(9));
        assert_eq!(
            lane.queue.len(),
            LANE_LIMIT,
            "the new move is dropped instead"
        );
        lane.enqueue(press(1));
        assert_eq!(lane.queue.len(), LANE_LIMIT + 1, "a press is kept");
        assert_eq!(lane.queue[0].params["windowsVirtualKeyCode"], 0);
        assert!(lane.queue.iter().all(|call| !call.is_droppable()));
    }

    #[test]
    fn a_full_lane_keeps_the_leave_move() {
        let mut lane = Lane::default();
        lane.enqueue(map(InputEvent::MouseLeave, 1.0));
        for vk in 0..(LANE_LIMIT as u32 - 1) {
            lane.enqueue(key(vk, true, None, none()));
        }
        lane.enqueue(press(1));
        assert_eq!(lane.queue.len(), LANE_LIMIT + 1, "nothing was dropped");
        assert!(lane.queue[0].is_leave(), "the leave is still first");

        let mut full = Lane::default();
        for vk in 0..(LANE_LIMIT as u32) {
            full.enqueue(key(vk, true, None, none()));
        }
        full.enqueue(map(InputEvent::MouseLeave, 1.0));
        assert_eq!(full.queue.len(), LANE_LIMIT + 1, "a late leave is kept");
        assert!(full.queue.back().is_some_and(CdpCall::is_leave));
    }

    #[test]
    fn generations_are_never_reused_across_lanes() {
        let start = Instant::now();
        let mut old = Lane::default();
        let stale = old.claim(start).unwrap();
        let mut recreated = Lane::default();
        recreated.enqueue(mv(1));
        let fresh = recreated.claim(start).unwrap();
        assert_ne!(stale, fresh);
        assert!(recreated.next(stale).is_none(), "the old drain stops");
        assert!(recreated.next(fresh).is_some());
    }

    #[test]
    fn one_drain_per_lane_until_idle_or_stalled() {
        let mut lane = Lane::default();
        let start = Instant::now();
        let first = lane.claim(start).expect("idle lane is claimed");
        assert!(lane.claim(start).is_none());
        lane.enqueue(mv(1));
        assert!(lane.next(first).is_some());
        assert!(lane.busy.is_some());
        assert!(lane.next(first).is_none());
        assert!(lane.busy.is_none(), "an empty queue idles the lane");
        assert!(lane.claim(start).is_some());
        assert!(
            lane.claim(start + STALL).is_some(),
            "a stalled lane is restarted"
        );
    }

    #[test]
    fn a_stale_drain_stops_after_a_restart() {
        let mut lane = Lane::default();
        let start = Instant::now();
        let old = lane.claim(start).unwrap();
        lane.enqueue(mv(1));
        lane.enqueue(press(1));
        let new = lane.claim(start + STALL).expect("stalled lane restarts");
        assert_ne!(old, new);
        assert!(lane.next(old).is_none(), "the old completion handler stops");
        assert_eq!(lane.queue.len(), 2, "and leaves the queue to the new drain");
        assert!(lane.next(new).is_some());
        assert!(lane.busy.is_some());
    }
}
