//! The sink runs on the core's threads and, inside attach and detach, on the main thread: it never blocks, it
//! only reads maps, emits and queues.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use as_wallpaper::{Cause, Event};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use super::input::{Input, Native};
use crate::desktop::{
    EVENT_ATTACHED, EVENT_ATTACH_FAILED, EVENT_DETACHED, EVENT_GEOMETRY, EVENT_LOST,
    EVENT_OCCLUSION, EVENT_REATTACHED, EVENT_SHELL_RESTARTED, EVENT_VISIBILITY,
};
use crate::models::*;
use crate::state::WindowStates;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn cause_name(cause: Cause) -> &'static str {
    match cause {
        Cause::ShellRestarted => "shellRestarted",
        Cause::LayerRebuilt => "layerRebuilt",
        Cause::Unlocked => "unlocked",
        Cause::Resumed => "resumed",
        Cause::DisplayChanged => "displayChanged",
        Cause::Verification => "verification",
        _ => "unknown",
    }
}

#[derive(Debug, Default)]
pub(crate) struct Bridge {
    labels: Mutex<HashMap<isize, String>>,
    input: Arc<Native>,
    occlusion: AtomicBool,
    occluded: Mutex<HashMap<String, bool>>,
    interactive: Mutex<HashSet<String>>,
    monitors: Mutex<HashMap<String, String>>,
}

impl Bridge {
    pub fn remember(&self, hwnd: isize, label: &str) {
        let mut labels = lock(&self.labels);
        labels.retain(|h, l| *h == hwnd || l != label);
        labels.insert(hwnd, label.to_string());
    }

    pub fn label(&self, hwnd: isize) -> Option<String> {
        lock(&self.labels).get(&hwnd).cloned()
    }

    /// Command threads only: `available_monitors()` must not be called from the sink.
    pub fn set_monitor_names(&self, names: HashMap<String, String>) {
        *lock(&self.monitors) = names;
    }

    pub fn monitor_name(&self, device: String) -> String {
        tauri_name(&lock(&self.monitors), device)
    }

    pub fn settle_interactive(
        &self,
        label: &str,
        interactive: bool,
        result: crate::Result<()>,
    ) -> crate::Result<()> {
        match result {
            Ok(()) => {
                lock(&self.interactive).remove(label);
                Ok(())
            }
            Err(crate::Error::Core(as_wallpaper::Error::NotAttached)) => {
                let mut wishes = lock(&self.interactive);
                if interactive {
                    wishes.insert(label.to_string());
                } else {
                    wishes.remove(label);
                }
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    pub fn apply_interactive(&self, label: &str, options: &mut AttachOptions) -> bool {
        let wanted = lock(&self.interactive).contains(label);
        if wanted {
            options.forward_mouse_input = true;
            options.forward_keyboard_input = true;
        }
        wanted
    }

    pub fn interactive_applied(&self, label: &str) {
        lock(&self.interactive).remove(label);
    }

    fn forget_hwnd(&self, hwnd: isize) {
        if let Some(label) = lock(&self.labels).remove(&hwnd) {
            lock(&self.occluded).remove(&label);
        }
        self.input.forget(hwnd);
    }

    /// When the window was attached the core reports `Lost` or `Detached` next and needs the label.
    pub fn window_destroyed(&self, label: &str, was_attached: bool) {
        let hwnds: Vec<isize> = lock(&self.labels)
            .iter()
            .filter(|(_, l)| l.as_str() == label)
            .map(|(h, _)| *h)
            .collect();
        for hwnd in hwnds {
            self.input.forget(hwnd);
            if !was_attached {
                lock(&self.labels).remove(&hwnd);
            }
        }
        if !was_attached {
            lock(&self.occluded).remove(label);
        }
        lock(&self.interactive).remove(label);
    }

    pub fn visibility(
        &self,
        entries: Vec<as_wallpaper::MonitorVisibility>,
    ) -> Vec<MonitorVisibility> {
        let labels = lock(&self.labels);
        let monitors = lock(&self.monitors);
        entries
            .into_iter()
            .map(|entry| to_payload(&labels, &monitors, entry))
            .collect()
    }

    pub fn occlusion_running(&self) -> bool {
        self.occlusion.load(Ordering::SeqCst)
    }

    pub fn start_occlusion<R: Runtime>(&self, app: &AppHandle<R>) {
        if self.occlusion.swap(true, Ordering::SeqCst) {
            return;
        }
        lock(&self.occluded).clear();
        for entry in self.visibility(as_wallpaper::visibility()) {
            self.emit_occlusion(app, &entry);
        }
    }

    pub fn stop_occlusion(&self) {
        self.occlusion.store(false, Ordering::SeqCst);
    }

    fn emit_occlusion<R: Runtime>(&self, app: &AppHandle<R>, entry: &MonitorVisibility) {
        let occluded = !entry.visible;
        for label in &entry.window_labels {
            let changed = lock(&self.occluded).insert(label.clone(), occluded) != Some(occluded);
            if changed {
                let _ = app.emit(
                    EVENT_OCCLUSION,
                    OcclusionEvent {
                        window_label: label.clone(),
                        occluded,
                    },
                );
            }
        }
    }

    pub fn handle<R: Runtime>(&self, app: &AppHandle<R>, states: &WindowStates, event: Event) {
        let window = |label: String| WindowEventPayload {
            window_label: label,
        };
        match event {
            Event::Input { hwnd, event } => {
                if let Some(label) = self.label(hwnd) {
                    self.input.push(app, hwnd, &label, &event);
                }
            }
            Event::Visibility(entry) => {
                let entry = {
                    let labels = lock(&self.labels);
                    let monitors = lock(&self.monitors);
                    to_payload(&labels, &monitors, entry)
                };
                if self.occlusion_running() {
                    self.emit_occlusion(app, &entry);
                }
                let _ = app.emit(EVENT_VISIBILITY, entry);
            }
            Event::Attached { hwnd, .. } => {
                if let Some(label) = self.label(hwnd) {
                    if states.set_attached(&label, true) {
                        let _ = app.emit(EVENT_ATTACHED, window(label));
                    }
                }
            }
            Event::AttachFailed { hwnd, error, .. } => {
                self.input.clear(hwnd);
                if let Some(label) = self.label(hwnd) {
                    states.clear_attached(&label);
                    let _ = app.emit(
                        EVENT_ATTACH_FAILED,
                        AttachFailedEvent {
                            window_label: label,
                            error: error.to_string(),
                        },
                    );
                }
            }
            Event::Reattached { hwnd, .. } => {
                if let Some(label) = self.label(hwnd) {
                    let _ = app.emit(EVENT_REATTACHED, window(label));
                }
            }
            Event::Detached { hwnd } => {
                self.input.clear(hwnd);
                if let Some(label) = self.label(hwnd) {
                    // Tauri's Destroyed came first and cleared the state; the label was kept for this event
                    // because the window was attached.
                    let gone = app.get_webview_window(&label).is_none();
                    if states.clear_attached(&label) || gone {
                        let _ = app.emit(EVENT_DETACHED, window(label.clone()));
                    }
                    if gone {
                        self.forget_hwnd(hwnd);
                    }
                }
            }
            Event::Lost { hwnd, cause } => {
                let label = self.label(hwnd);
                self.forget_hwnd(hwnd);
                if let Some(label) = label {
                    states.remove(&label);
                    let _ = app.emit(
                        EVENT_LOST,
                        LostEvent {
                            window_label: label,
                            cause: cause_name(cause).to_string(),
                        },
                    );
                }
            }
            Event::Geometry {
                hwnd,
                rect,
                scale,
                monitor,
            } => {
                if let Some(label) = self.label(hwnd) {
                    let _ = app.emit(
                        EVENT_GEOMETRY,
                        GeometryEvent {
                            window_label: label,
                            rect: ScreenRect {
                                x: rect.x,
                                y: rect.y,
                                width: rect.width,
                                height: rect.height,
                            },
                            scale,
                            monitor: monitor.map(|device| self.monitor_name(device)),
                        },
                    );
                }
            }
            Event::ShellRestarted { crash_loop } => {
                let _ = app.emit(EVENT_SHELL_RESTARTED, ShellRestartedEvent { crash_loop });
            }
            _ => {}
        }
    }
}

pub(crate) fn tauri_name(monitors: &HashMap<String, String>, device: String) -> String {
    match monitors.get(&device) {
        Some(name) => name.clone(),
        None => device,
    }
}

fn to_payload(
    labels: &HashMap<isize, String>,
    monitors: &HashMap<String, String>,
    entry: as_wallpaper::MonitorVisibility,
) -> MonitorVisibility {
    MonitorVisibility {
        monitor: tauri_name(monitors, entry.monitor),
        window_labels: entry
            .hwnds
            .iter()
            .filter_map(|hwnd| labels.get(hwnd).cloned())
            .collect(),
        visible: entry.visible,
        reasons: entry
            .reasons
            .names()
            .into_iter()
            .map(String::from)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use as_wallpaper::Reasons;
    use tauri::test::{mock_builder, mock_context, noop_assets, MockRuntime};
    use tauri::Listener;

    fn recording_app() -> (tauri::App<MockRuntime>, Arc<Mutex<Vec<String>>>) {
        let app = mock_builder()
            .build(mock_context(noop_assets()))
            .expect("mock app");
        let seen = Arc::new(Mutex::new(Vec::new()));
        for name in [EVENT_ATTACHED, EVENT_DETACHED, EVENT_LOST] {
            let seen = Arc::clone(&seen);
            app.listen_any(name, move |event| {
                lock(&seen).push(format!("{name} {}", event.payload()));
            });
        }
        (app, seen)
    }

    fn destroyed(bridge: &Bridge, states: &WindowStates, label: &str) {
        let was_attached = states.is_attached(label);
        states.remove(label);
        bridge.window_destroyed(label, was_attached);
    }

    #[test]
    fn host_close_sends_detached_when_destroyed_comes_first() {
        let (app, seen) = recording_app();
        let bridge = Bridge::default();
        let states = WindowStates::default();
        bridge.remember(42, "wallpaper");
        states.set_attached("wallpaper", true);

        destroyed(&bridge, &states, "wallpaper");
        assert!(lock(&seen).is_empty());
        bridge.handle(app.handle(), &states, Event::Detached { hwnd: 42 });

        assert_eq!(
            *lock(&seen),
            vec![r#"wallpaper://detached {"windowLabel":"wallpaper"}"#.to_string()]
        );
        assert_eq!(bridge.label(42), None, "the handle is forgotten");
        assert!(!states.is_attached("wallpaper"));
    }

    #[test]
    fn lost_then_destroyed_sends_only_lost() {
        let (app, seen) = recording_app();
        let bridge = Bridge::default();
        let states = WindowStates::default();
        bridge.remember(42, "wallpaper");
        states.set_attached("wallpaper", true);

        bridge.handle(
            app.handle(),
            &states,
            Event::Lost {
                hwnd: 42,
                cause: Cause::ShellRestarted,
            },
        );
        destroyed(&bridge, &states, "wallpaper");
        bridge.handle(app.handle(), &states, Event::Detached { hwnd: 42 });

        assert_eq!(
            *lock(&seen),
            vec![
                r#"wallpaper://lost {"windowLabel":"wallpaper","cause":"shellRestarted"}"#
                    .to_string()
            ]
        );
        assert_eq!(bridge.label(42), None);
        assert!(!states.is_attached("wallpaper"));
    }

    #[test]
    fn detached_while_the_window_exists_then_destroyed_sends_one_detached() {
        let (app, seen) = recording_app();
        let _window =
            tauri::WebviewWindowBuilder::new(&app, "wallpaper", tauri::WebviewUrl::default())
                .build()
                .expect("mock window");
        let bridge = Bridge::default();
        let states = WindowStates::default();
        bridge.remember(42, "wallpaper");
        states.set_attached("wallpaper", true);

        bridge.handle(app.handle(), &states, Event::Detached { hwnd: 42 });
        assert_eq!(bridge.label(42).as_deref(), Some("wallpaper"));
        destroyed(&bridge, &states, "wallpaper");
        bridge.handle(app.handle(), &states, Event::Detached { hwnd: 42 });

        assert_eq!(
            *lock(&seen),
            vec![r#"wallpaper://detached {"windowLabel":"wallpaper"}"#.to_string()]
        );
        assert_eq!(bridge.label(42), None, "the label is forgotten");
        assert!(!states.is_attached("wallpaper"));
    }

    #[test]
    fn closing_a_window_that_was_never_attached_sends_nothing() {
        let (app, seen) = recording_app();
        let bridge = Bridge::default();
        let states = WindowStates::default();
        bridge.remember(7, "pending");

        destroyed(&bridge, &states, "pending");
        bridge.handle(app.handle(), &states, Event::Detached { hwnd: 7 });
        assert!(lock(&seen).is_empty());
    }

    #[test]
    fn attached_event_is_sent_once() {
        let (app, seen) = recording_app();
        let bridge = Bridge::default();
        let states = WindowStates::default();
        bridge.remember(9, "wallpaper");
        let info = as_wallpaper::Attached {
            mode: as_wallpaper::DesktopMode::Raised,
            rect: as_wallpaper::Rect::new(0, 0, 10, 10),
            scale: 1.0,
            monitor: None,
            pending: false,
            icons: as_wallpaper::Icons::Above,
        };
        for _ in 0..2 {
            bridge.handle(
                app.handle(),
                &states,
                Event::Attached {
                    hwnd: 9,
                    info: info.clone(),
                },
            );
        }
        assert_eq!(lock(&seen).len(), 1);
        assert!(states.is_attached("wallpaper"));
    }

    fn not_attached() -> crate::Result<()> {
        Err(crate::Error::Core(as_wallpaper::Error::NotAttached))
    }

    #[test]
    fn set_interactive_false_on_a_detached_window_succeeds() {
        let bridge = Bridge::default();
        assert!(bridge
            .settle_interactive("wallpaper", false, not_attached())
            .is_ok());
        let mut options = AttachOptions::default();
        assert!(!bridge.apply_interactive("wallpaper", &mut options));
        assert!(!options.forward_mouse_input && !options.forward_keyboard_input);
    }

    #[test]
    fn set_interactive_true_on_a_detached_window_applies_at_the_next_attach() {
        let bridge = Bridge::default();
        assert!(bridge
            .settle_interactive("wallpaper", true, not_attached())
            .is_ok());

        let mut options = AttachOptions::default();
        assert!(bridge.apply_interactive("wallpaper", &mut options));
        assert!(options.forward_mouse_input && options.forward_keyboard_input);

        let mut retry = AttachOptions::default();
        assert!(bridge.apply_interactive("wallpaper", &mut retry));
        bridge.interactive_applied("wallpaper");
        let mut later = AttachOptions::default();
        assert!(!bridge.apply_interactive("wallpaper", &mut later));
    }

    #[test]
    fn set_interactive_false_cancels_the_wish_and_other_errors_pass_through() {
        let bridge = Bridge::default();
        bridge
            .settle_interactive("wallpaper", true, not_attached())
            .unwrap();
        bridge
            .settle_interactive("wallpaper", false, not_attached())
            .unwrap();
        let mut options = AttachOptions::default();
        assert!(!bridge.apply_interactive("wallpaper", &mut options));

        let invalid = Err(crate::Error::Core(as_wallpaper::Error::InvalidWindow));
        assert!(bridge
            .settle_interactive("wallpaper", true, invalid)
            .is_err());
        assert!(bridge.settle_interactive("wallpaper", true, Ok(())).is_ok());
    }

    #[test]
    fn remember_keeps_one_handle_per_label() {
        let bridge = Bridge::default();
        bridge.remember(1, "wallpaper");
        bridge.remember(2, "wallpaper");
        bridge.remember(3, "other");
        assert_eq!(bridge.label(1), None);
        assert_eq!(bridge.label(2).as_deref(), Some("wallpaper"));
        assert_eq!(bridge.label(3).as_deref(), Some("other"));
    }

    #[test]
    fn visibility_names_labels_and_reasons() {
        let bridge = Bridge::default();
        bridge.remember(7, "wallpaper");
        let payload = bridge.visibility(vec![as_wallpaper::MonitorVisibility {
            monitor: r"\\.\DISPLAY1".into(),
            hwnds: vec![7, 8],
            visible: false,
            reasons: Reasons::COVERED.union(Reasons::ON_BATTERY),
        }]);
        assert_eq!(payload.len(), 1);
        assert_eq!(payload[0].monitor, r"\\.\DISPLAY1");
        assert_eq!(payload[0].window_labels, vec!["wallpaper".to_string()]);
        assert!(!payload[0].visible);
        assert_eq!(payload[0].reasons, vec!["covered", "onBattery"]);
    }

    fn names(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(device, name)| (device.to_string(), name.to_string()))
            .collect()
    }

    #[test]
    fn tauri_names_replace_core_names_and_unknown_ones_stay() {
        let map = names(&[("DP-1", "DELL U2720Q")]);
        assert_eq!(tauri_name(&map, "DP-1".into()), "DELL U2720Q");
        assert_eq!(tauri_name(&map, "HDMI-1".into()), "HDMI-1");
        assert_eq!(tauri_name(&HashMap::new(), "DP-1".into()), "DP-1");
    }

    #[test]
    fn visibility_names_monitors_as_tauri_does() {
        let bridge = Bridge::default();
        let entry = |monitor: &str| as_wallpaper::MonitorVisibility {
            monitor: monitor.into(),
            hwnds: Vec::new(),
            visible: true,
            reasons: Reasons::NONE,
        };
        let payload = bridge.visibility(vec![entry("DP-1")]);
        assert_eq!(payload[0].monitor, "DP-1");

        bridge.set_monitor_names(names(&[("DP-1", "DELL U2720Q")]));
        let payload = bridge.visibility(vec![entry("DP-1"), entry("HDMI-1")]);
        assert_eq!(payload[0].monitor, "DELL U2720Q");
        assert_eq!(payload[1].monitor, "HDMI-1");

        bridge.set_monitor_names(names(&[("HDMI-1", "LG HDR 4K")]));
        let payload = bridge.visibility(vec![entry("DP-1"), entry("HDMI-1")]);
        assert_eq!(payload[0].monitor, "DP-1");
        assert_eq!(payload[1].monitor, "LG HDR 4K");
    }

    #[test]
    fn sink_events_name_monitors_from_the_map() {
        let app = mock_builder()
            .build(mock_context(noop_assets()))
            .expect("mock app");
        let seen = Arc::new(Mutex::new(Vec::new()));
        for name in [EVENT_GEOMETRY, EVENT_VISIBILITY] {
            let seen = Arc::clone(&seen);
            app.listen_any(name, move |event| {
                lock(&seen).push(event.payload().to_string());
            });
        }
        let bridge = Bridge::default();
        let states = WindowStates::default();
        bridge.remember(3, "wallpaper");
        bridge.set_monitor_names(names(&[("DP-1", "DELL U2720Q")]));

        let geometry = |monitor: &str| Event::Geometry {
            hwnd: 3,
            rect: as_wallpaper::Rect::new(0, 0, 2560, 1440),
            scale: 1.0,
            monitor: Some(monitor.into()),
        };
        bridge.handle(app.handle(), &states, geometry("DP-1"));
        bridge.handle(app.handle(), &states, geometry("HDMI-1"));
        bridge.handle(
            app.handle(),
            &states,
            Event::Visibility(as_wallpaper::MonitorVisibility {
                monitor: "DP-1".into(),
                hwnds: vec![3],
                visible: true,
                reasons: Reasons::NONE,
            }),
        );

        let seen = lock(&seen);
        assert_eq!(seen.len(), 3, "{seen:?}");
        assert!(
            seen[0].contains(r#""monitor":"DELL U2720Q""#),
            "{}",
            seen[0]
        );
        assert!(seen[1].contains(r#""monitor":"HDMI-1""#), "{}", seen[1]);
        assert!(
            seen[2].contains(r#""monitor":"DELL U2720Q""#),
            "{}",
            seen[2]
        );
        assert!(
            seen[2].contains(r#""windowLabels":["wallpaper"]"#),
            "{}",
            seen[2]
        );
    }

    #[test]
    fn destroyed_window_keeps_its_label_while_attached() {
        let bridge = Bridge::default();
        bridge.remember(5, "attached");
        bridge.remember(6, "pinned");
        bridge.window_destroyed("attached", true);
        bridge.window_destroyed("pinned", false);
        assert_eq!(bridge.label(5).as_deref(), Some("attached"));
        assert_eq!(bridge.label(6), None);
    }

    #[test]
    fn causes_have_camel_case_names() {
        assert_eq!(cause_name(Cause::ShellRestarted), "shellRestarted");
        assert_eq!(cause_name(Cause::LayerRebuilt), "layerRebuilt");
        assert_eq!(cause_name(Cause::DisplayChanged), "displayChanged");
    }
}
