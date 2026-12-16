//! Events go to the WKWebView's responder methods, never `-[NSWindow sendEvent:]`: the window would run its
//! own handling first, and a mouse-down there can make the wallpaper the key window and bring the app
//! forward.
//! Scrolls and the back and forward buttons have no NSEvent constructor with their fields: they are CGEvents
//! wrapped with `+[NSEvent eventWithCGEvent:]`.
//! WKWebView resends a key press the page leaves unhandled through `-[NSApp sendEvent:]`, which runs the main
//! menu's key equivalents, so Command shortcuts are never mirrored (`ns_map`); other unhandled keys are still
//! resent.
//! The WKWebView is the first `WKWebView` under `WebviewWindow::ns_view`, not found through `with_webview`:
//! that needs Tauri's `wry` feature, which brings objc2's `exception` feature and a build step that needs an
//! Apple C compiler.
//! A right mouse-down the page does not cancel may show WKWebView's native context menu, which holds the main
//! thread until it closes; no public API stops it without subclassing wry's WKWebView.

use std::ffi::c_void;
use std::sync::Arc;
use std::time::Instant;

use as_wallpaper::InputEvent;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, NSObjectProtocol};
use objc2::{msg_send, ClassType, Encoding, MainThreadMarker, Message, RefEncode};
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType, NSScreen, NSView, NSWindow};
use objc2_foundation::{NSPoint, NSProcessInfo, NSString};
use tauri::{AppHandle, Manager, Runtime};

use super::lane::Lanes;
use super::ns_map::{self, KeyKind, MouseKind, NsButton, NsInput, NsKey, NsMouse, NsScroll, Wheel};
use super::Input;

#[repr(C)]
struct CGEventRef {
    _private: [u8; 0],
}

// SAFETY: `CGEventRef` is the opaque `struct __CGEvent`, passed by pointer.
unsafe impl RefEncode for CGEventRef {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__CGEvent", &[]));
}

const SCROLL_UNIT_PIXEL: u32 = 0;
const OTHER_MOUSE_DOWN: u32 = 25;
const OTHER_MOUSE_UP: u32 = 26;
const OTHER_MOUSE_DRAGGED: u32 = 27;
const MOUSE_BUTTON_CENTER: u32 = 2;
const FIELD_CLICK_STATE: u32 = 1;
const FIELD_BUTTON_NUMBER: u32 = 3;
const FIELD_WINDOW_UNDER_POINTER: u32 = 91;
const FIELD_WINDOW_UNDER_POINTER_THAT_CAN_HANDLE: u32 = 92;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventCreateScrollWheelEvent2(
        source: *const c_void,
        units: u32,
        wheel_count: u32,
        wheel1: i32,
        wheel2: i32,
        wheel3: i32,
    ) -> *mut CGEventRef;
    fn CGEventCreateMouseEvent(
        source: *const c_void,
        mouse_type: u32,
        location: NSPoint,
        button: u32,
    ) -> *mut CGEventRef;
    fn CGEventSetLocation(event: *mut CGEventRef, location: NSPoint);
    fn CGEventSetIntegerValueField(event: *mut CGEventRef, field: u32, value: i64);
    fn CGEventSetFlags(event: *mut CGEventRef, flags: u64);
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: *const c_void);
}

#[derive(Debug, Default)]
pub(crate) struct AppKit {
    lanes: Lanes<Wheel>,
}

impl Input for AppKit {
    const DELIVERS: bool = true;

    fn push<R: Runtime>(
        self: &Arc<Self>,
        app: &AppHandle<R>,
        hwnd: isize,
        label: &str,
        event: &InputEvent,
    ) {
        if !self.lanes.push(hwnd, event, Instant::now()) {
            return;
        }
        let Some(window) = app.get_webview_window(label) else {
            self.forget(hwnd);
            return;
        };
        let input = Arc::clone(self);
        let main = window.clone();
        let started = window.run_on_main_thread(move || {
            // On the main thread Tauri answers at once, without waiting.
            let content = main.ns_view().unwrap_or(std::ptr::null_mut());
            input.drain(hwnd, content);
        });
        if started.is_err() {
            self.lanes.idle(hwnd);
        }
    }

    fn clear(&self, hwnd: isize) {
        self.lanes.clear(hwnd);
    }

    fn forget(&self, hwnd: isize) {
        self.lanes.forget(hwnd);
    }
}

impl AppKit {
    fn drain(&self, hwnd: isize, content: *mut c_void) {
        let target = MainThreadMarker::new().and_then(|mtm| Target::of(content, hwnd, mtm));
        let Some(target) = target else {
            self.lanes.idle(hwnd);
            return;
        };
        while let Some(input) = self.lanes.next(hwnd, |action, wheel| {
            ns_map::describe(action, target.scale, wheel)
        }) {
            if let Some(input) = input {
                target.deliver(&input);
            }
        }
    }
}

fn web_view(view: &NSView, class: &AnyClass) -> Option<Retained<NSView>> {
    if view.isKindOfClass(class) {
        return Some(view.retain());
    }
    let subviews = view.subviews();
    (0..subviews.count()).find_map(|index| web_view(&subviews.objectAtIndex(index), class))
}

struct Target {
    view: Retained<NSView>,
    window: Retained<NSWindow>,
    scale: f64,
    height: f64,
    number: isize,
    primary_height: f64,
}

impl Target {
    fn of(content: *mut c_void, hwnd: isize, mtm: MainThreadMarker) -> Option<Self> {
        // SAFETY: the window's content view from Tauri, on the main thread
        // while the window exists; retained here for the drain.
        let content = unsafe { Retained::retain(content.cast::<NSView>()) }?;
        let view = web_view(&content, AnyClass::get(c"WKWebView")?)?;
        let window = view.window()?;
        let scale = as_wallpaper::state(hwnd)
            .map(|state| f64::from(state.scale))
            .filter(|scale: &f64| scale.is_finite() && *scale > 0.0)
            .unwrap_or_else(|| window.backingScaleFactor());
        let primary_height = NSScreen::screens(mtm)
            .firstObject()
            .map_or(0.0, |screen| screen.frame().size.height);
        Some(Self {
            scale,
            height: window.frame().size.height,
            number: window.windowNumber(),
            primary_height,
            view,
            window,
        })
    }

    fn deliver(&self, input: &NsInput) {
        match input {
            NsInput::Mouse(mouse) => self.mouse(mouse),
            NsInput::Scroll(scroll) => self.scroll(scroll),
            NsInput::Key(key) => self.key(key),
        }
    }

    fn now() -> f64 {
        NSProcessInfo::processInfo().systemUptime()
    }

    fn location(&self, x: f64, y: f64) -> NSPoint {
        let (x, y) = ns_map::window_point(x, y, self.height);
        NSPoint::new(x, y)
    }

    fn mouse(&self, mouse: &NsMouse) {
        let location = self.location(mouse.x, mouse.y);
        let flags = NSEventModifierFlags(mouse.flags as usize);
        let kind = match mouse.kind {
            MouseKind::Entered | MouseKind::Exited => {
                let entered = mouse.kind == MouseKind::Entered;
                let kind = if entered {
                    NSEventType::MouseEntered
                } else {
                    NSEventType::MouseExited
                };
                // SAFETY: no user data (a null pointer).
                let event = unsafe {
                    NSEvent::enterExitEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_trackingNumber_userData(
                        kind,
                        location,
                        flags,
                        Self::now(),
                        self.number,
                        None,
                        0,
                        0,
                        std::ptr::null_mut(),
                    )
                };
                if let Some(event) = event {
                    if entered {
                        self.view.mouseEntered(&event);
                    } else {
                        self.view.mouseExited(&event);
                    }
                }
                return;
            }
            MouseKind::Moved => NSEventType::MouseMoved,
            MouseKind::Dragged(NsButton::Left) => NSEventType::LeftMouseDragged,
            MouseKind::Dragged(NsButton::Right) => NSEventType::RightMouseDragged,
            MouseKind::Down(NsButton::Left) => NSEventType::LeftMouseDown,
            MouseKind::Down(NsButton::Right) => NSEventType::RightMouseDown,
            MouseKind::Up(NsButton::Left) => NSEventType::LeftMouseUp,
            MouseKind::Up(NsButton::Right) => NSEventType::RightMouseUp,
            MouseKind::Dragged(NsButton::Other(number)) => {
                return self.other(OTHER_MOUSE_DRAGGED, number, mouse, location);
            }
            MouseKind::Down(NsButton::Other(number)) => {
                return self.other(OTHER_MOUSE_DOWN, number, mouse, location);
            }
            MouseKind::Up(NsButton::Other(number)) => {
                return self.other(OTHER_MOUSE_UP, number, mouse, location);
            }
        };
        let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            kind,
            location,
            flags,
            Self::now(),
            self.number,
            None,
            0,
            mouse.clicks as isize,
            mouse.pressure,
        );
        let Some(event) = event else {
            return;
        };
        match mouse.kind {
            MouseKind::Moved => self.view.mouseMoved(&event),
            MouseKind::Dragged(NsButton::Left) => self.view.mouseDragged(&event),
            MouseKind::Dragged(_) => self.view.rightMouseDragged(&event),
            MouseKind::Down(NsButton::Left) => self.view.mouseDown(&event),
            MouseKind::Down(_) => self.view.rightMouseDown(&event),
            MouseKind::Up(NsButton::Left) => self.view.mouseUp(&event),
            MouseKind::Up(_) => self.view.rightMouseUp(&event),
            MouseKind::Entered | MouseKind::Exited => {}
        }
    }

    fn global(&self, location: NSPoint) -> NSPoint {
        let screen = self.window.convertPointToScreen(location);
        NSPoint::new(screen.x, self.primary_height - screen.y)
    }

    fn wrap(
        &self,
        cg: *mut CGEventRef,
        location: NSPoint,
        flags: u64,
    ) -> Option<Retained<NSEvent>> {
        if cg.is_null() {
            return None;
        }
        // SAFETY: `cg` is a CGEvent this file created and owns; the NSEvent
        // keeps its own reference, so ours is released after wrapping.
        unsafe {
            CGEventSetLocation(cg, self.global(location));
            CGEventSetFlags(cg, flags);
            let number = self.number as i64;
            CGEventSetIntegerValueField(cg, FIELD_WINDOW_UNDER_POINTER, number);
            CGEventSetIntegerValueField(cg, FIELD_WINDOW_UNDER_POINTER_THAT_CAN_HANDLE, number);
            let event: Option<Retained<NSEvent>> =
                msg_send![NSEvent::class(), eventWithCGEvent: cg];
            CFRelease(cg.cast::<c_void>().cast_const());
            event
        }
    }

    fn other(&self, kind: u32, number: i64, mouse: &NsMouse, location: NSPoint) {
        // SAFETY: plain CGEvent creation and field setters; no event source.
        let cg = unsafe {
            let cg = CGEventCreateMouseEvent(
                std::ptr::null(),
                kind,
                self.global(location),
                MOUSE_BUTTON_CENTER,
            );
            if !cg.is_null() {
                CGEventSetIntegerValueField(cg, FIELD_BUTTON_NUMBER, number);
                CGEventSetIntegerValueField(cg, FIELD_CLICK_STATE, mouse.clicks);
            }
            cg
        };
        let Some(event) = self.wrap(cg, location, mouse.flags) else {
            return;
        };
        match kind {
            OTHER_MOUSE_DOWN => self.view.otherMouseDown(&event),
            OTHER_MOUSE_UP => self.view.otherMouseUp(&event),
            _ => self.view.otherMouseDragged(&event),
        }
    }

    fn scroll(&self, scroll: &NsScroll) {
        if scroll.vertical == 0 && scroll.horizontal == 0 {
            return;
        }
        let location = self.location(scroll.x, scroll.y);
        // SAFETY: plain CGEvent creation; no event source.
        let cg = unsafe {
            CGEventCreateScrollWheelEvent2(
                std::ptr::null(),
                SCROLL_UNIT_PIXEL,
                2,
                scroll.vertical,
                scroll.horizontal,
                0,
            )
        };
        if let Some(event) = self.wrap(cg, location, scroll.flags) {
            self.view.scrollWheel(&event);
        }
    }

    fn key(&self, key: &NsKey) {
        let kind = match key.kind {
            KeyKind::Down => NSEventType::KeyDown,
            KeyKind::Up => NSEventType::KeyUp,
            KeyKind::FlagsChanged => NSEventType::FlagsChanged,
        };
        let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            kind,
            NSPoint::new(0.0, 0.0),
            NSEventModifierFlags(key.flags as usize),
            Self::now(),
            self.number,
            None,
            &NSString::from_str(&key.characters),
            &NSString::from_str(&key.ignoring),
            key.repeat,
            key.key_code,
        );
        let Some(event) = event else {
            return;
        };
        match key.kind {
            KeyKind::Down => self.view.keyDown(&event),
            KeyKind::Up => self.view.keyUp(&event),
            KeyKind::FlagsChanged => self.view.flagsChanged(&event),
        }
    }
}
