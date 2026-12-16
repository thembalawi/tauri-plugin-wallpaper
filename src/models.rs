use serde::{Deserialize, Serialize};
use tauri::WebviewWindow;

/// Which features are available at runtime, so frontends can feature-detect
/// instead of relying on rejected calls.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub platform: &'static str,
    pub attach: bool,
    pub detach: bool,
    pub reset: bool,
    pub pin: bool,
    pub unpin: bool,
    /// Mouse and keyboard delivery to attached windows.
    pub input_forwarding: bool,
    /// Whether `setInteractive` can turn input on and off for an attached window.
    pub interactive: bool,
    /// Occlusion monitoring (`wallpaper://occlusion` events).
    pub occlusion: bool,
    /// Setting/getting the OS wallpaper image.
    pub wallpaper_image: bool,
    /// True when an attached wallpaper covers the desktop icons (they are
    /// hidden while it is attached), false when they show above it or the
    /// desktop draws none. `None` when `attach` is false.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icons_covered: Option<bool>,
    /// Where the desktop icons are relative to an attached wallpaper.
    /// `None` when `attach` is false.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icons: Option<DesktopIcons>,
    /// True when keys can reach an attached wallpaper, so
    /// `forward_keyboard_input` and `setInteractive` have an effect on keys;
    /// false when the system needs a permission the user has not granted, or
    /// keys cannot reach it. `None` when `attach` is false.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyboard_input: Option<bool>,
}

/// Where the desktop icons are relative to an attached wallpaper: `Above`
/// it, hidden because the wallpaper `Covered` the desktop's opaque icon
/// window, or `Absent` from this desktop. `Unknown` is a value this
/// version cannot name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum DesktopIcons {
    Above,
    Covered,
    Absent,
    Unknown,
}

/// Attach behavior options. The input flags take effect where input
/// delivery is available (reflected in [`Capabilities`]).
#[derive(Debug, Clone, Default)]
pub struct AttachOptions {
    pub forward_mouse_input: bool,
    pub forward_keyboard_input: bool,
    /// The monitor the window covers: a name from `available_monitors()`,
    /// or a monitor name from a visibility or geometry event; `None` keeps
    /// the window's current bounds.
    pub monitor: Option<String>,
}

impl From<&AttachRequest> for AttachOptions {
    fn from(request: &AttachRequest) -> Self {
        Self {
            forward_mouse_input: request.forward_mouse_input,
            forward_keyboard_input: request.forward_keyboard_input,
            monitor: request.monitor.clone(),
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachRequest {
    pub window_label: String,
    #[serde(default)]
    pub forward_mouse_input: bool,
    #[serde(default)]
    pub forward_keyboard_input: bool,
    #[serde(default)]
    pub monitor: Option<String>,
}

impl AttachRequest {
    pub fn new(window_label: &str) -> Self {
        Self {
            window_label: window_label.to_string(),
            forward_mouse_input: false,
            forward_keyboard_input: false,
            monitor: None,
        }
    }
    pub fn with_input_forwarding(mut self, mouse: bool, keyboard: bool) -> Self {
        self.forward_mouse_input = mouse;
        self.forward_keyboard_input = keyboard;
        self
    }
    pub fn with_monitor(mut self, monitor: &str) -> Self {
        self.monitor = Some(monitor.to_string());
        self
    }
    pub fn from_webview_window<R: tauri::Runtime>(webview_window: &WebviewWindow<R>) -> Self {
        Self::new(webview_window.label())
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetachRequest {
    pub window_label: String,
}

impl DetachRequest {
    pub fn new(window_label: &str) -> Self {
        Self {
            window_label: window_label.to_string(),
        }
    }
    pub fn from_webview_window<R: tauri::Runtime>(webview_window: &WebviewWindow<R>) -> Self {
        Self {
            window_label: webview_window.label().to_string(),
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PinRequest {
    pub window_label: String,
}

impl PinRequest {
    pub fn new(window_label: &str) -> Self {
        Self {
            window_label: window_label.to_string(),
        }
    }
    pub fn from_webview_window<R: tauri::Runtime>(webview_window: &WebviewWindow<R>) -> Self {
        Self {
            window_label: webview_window.label().to_string(),
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnpinRequest {
    pub window_label: String,
}

impl UnpinRequest {
    pub fn new(window_label: &str) -> Self {
        Self {
            window_label: window_label.to_string(),
        }
    }
    pub fn from_webview_window<R: tauri::Runtime>(webview_window: &WebviewWindow<R>) -> Self {
        Self {
            window_label: webview_window.label().to_string(),
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowLabelRequest {
    pub window_label: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InteractiveRequest {
    pub window_label: String,
    pub interactive: bool,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WallpaperImageRequest {
    pub path: String,
}

/// Payload of `wallpaper://attached|detached|pinned|unpinned|reattached`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowEventPayload {
    pub window_label: String,
}

/// Payload of `wallpaper://occlusion`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcclusionEvent {
    pub window_label: String,
    pub occluded: bool,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopIconsRequest {
    pub visible: bool,
}

/// Wallpaper visibility on one monitor: the reply of `visibility` and the
/// payload of `wallpaper://visibility`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorVisibility {
    /// The monitor's name as `available_monitors()` reports it. A monitor
    /// not yet matched to `available_monitors()`, or one whose name it gives
    /// to several monitors, keeps the device name the system reports for it.
    /// Either name works as [`AttachOptions::monitor`].
    pub monitor: String,
    /// Labels of the attached windows on this monitor.
    pub window_labels: Vec<String>,
    /// True when nothing hides the desktop on this monitor.
    pub visible: bool,
    /// Conditions on the monitor. `fullscreen`, `covered`, `locked` and
    /// `displayOff` hide the wallpaper; `onBattery`, `batterySaver` and
    /// `remoteSession` are reported while it stays visible.
    pub reasons: Vec<String>,
}

/// Payload of `wallpaper://lost`: the desktop layer went away and took the
/// window with it. The window is destroyed; recreate it and attach again.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LostEvent {
    pub window_label: String,
    /// `shellRestarted` or `layerRebuilt`.
    pub cause: String,
}

/// Payload of `wallpaper://attach-failed`: an attach that waited for the
/// desktop layer did not complete.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachFailedEvent {
    pub window_label: String,
    pub error: String,
}

/// Payload of `wallpaper://shell-restarted`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellRestartedEvent {
    /// True on a second restart within 30 s; automatic recovery then stops.
    pub crash_loop: bool,
}

/// A screen rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Payload of `wallpaper://geometry`: an attached window's placement or
/// scale changed (display change, DPI change, recovery).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GeometryEvent {
    pub window_label: String,
    pub rect: ScreenRect,
    /// Physical pixels per logical pixel on the window's monitor.
    pub scale: f32,
    /// The monitor's name, matching `available_monitors()` as in
    /// [`MonitorVisibility::monitor`].
    pub monitor: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_deserialize_camel_case_payload() {
        let json = r#"{"windowLabel":"main"}"#;

        let attach: AttachRequest = serde_json::from_str(json).unwrap();
        assert_eq!(attach.window_label, "main");

        let detach: DetachRequest = serde_json::from_str(json).unwrap();
        assert_eq!(detach.window_label, "main");

        let pin: PinRequest = serde_json::from_str(json).unwrap();
        assert_eq!(pin.window_label, "main");

        let unpin: UnpinRequest = serde_json::from_str(json).unwrap();
        assert_eq!(unpin.window_label, "main");
    }

    #[test]
    fn attach_request_new_fields_default_for_old_payloads() {
        let attach: AttachRequest = serde_json::from_str(r#"{"windowLabel":"main"}"#).unwrap();
        assert!(!attach.forward_mouse_input);
        assert!(!attach.forward_keyboard_input);
        assert!(attach.monitor.is_none());
    }

    #[test]
    fn attach_request_deserializes_all_options() {
        let json = r#"{"windowLabel":"w","forwardMouseInput":true,"forwardKeyboardInput":true,"monitor":"DISPLAY1"}"#;
        let attach: AttachRequest = serde_json::from_str(json).unwrap();
        assert!(attach.forward_mouse_input);
        assert!(attach.forward_keyboard_input);
        assert_eq!(attach.monitor.as_deref(), Some("DISPLAY1"));

        let options = AttachOptions::from(&attach);
        assert!(options.forward_mouse_input);
        assert!(options.forward_keyboard_input);
        assert_eq!(options.monitor.as_deref(), Some("DISPLAY1"));
    }

    #[test]
    fn requests_serialize_camel_case() {
        let attach = AttachRequest::new("wallpaper");
        let json = serde_json::to_value(&attach).unwrap();
        assert_eq!(json["windowLabel"], "wallpaper");
        assert_eq!(json["forwardMouseInput"], false);

        let detach = DetachRequest::new("wallpaper");
        assert_eq!(
            serde_json::to_string(&detach).unwrap(),
            r#"{"windowLabel":"wallpaper"}"#
        );
    }

    #[test]
    fn requests_reject_snake_case_payload() {
        let json = r#"{"window_label":"main"}"#;
        assert!(serde_json::from_str::<AttachRequest>(json).is_err());
    }

    #[test]
    fn interactive_request_deserializes() {
        let json = r#"{"windowLabel":"pin","interactive":true}"#;
        let request: InteractiveRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.window_label, "pin");
        assert!(request.interactive);
    }

    #[test]
    fn event_payloads_serialize_camel_case() {
        let event = OcclusionEvent {
            window_label: "wallpaper".into(),
            occluded: true,
        };
        assert_eq!(
            serde_json::to_string(&event).unwrap(),
            r#"{"windowLabel":"wallpaper","occluded":true}"#
        );
    }

    #[test]
    fn new_event_payloads_serialize_camel_case() {
        let visibility = MonitorVisibility {
            monitor: "\\\\.\\DISPLAY1".into(),
            window_labels: vec!["wallpaper".into()],
            visible: false,
            reasons: vec!["covered".into()],
        };
        let json = serde_json::to_value(&visibility).unwrap();
        assert_eq!(json["windowLabels"][0], "wallpaper");
        assert_eq!(json["visible"], false);
        assert_eq!(json["reasons"][0], "covered");

        let lost = LostEvent {
            window_label: "wallpaper".into(),
            cause: "shellRestarted".into(),
        };
        assert_eq!(
            serde_json::to_string(&lost).unwrap(),
            r#"{"windowLabel":"wallpaper","cause":"shellRestarted"}"#
        );

        let failed = AttachFailedEvent {
            window_label: "wallpaper".into(),
            error: "the desktop layer was not found".into(),
        };
        assert_eq!(
            serde_json::to_string(&failed).unwrap(),
            r#"{"windowLabel":"wallpaper","error":"the desktop layer was not found"}"#
        );

        let restarted = ShellRestartedEvent { crash_loop: true };
        assert_eq!(
            serde_json::to_string(&restarted).unwrap(),
            r#"{"crashLoop":true}"#
        );

        let geometry = GeometryEvent {
            window_label: "wallpaper".into(),
            rect: ScreenRect {
                x: -1920,
                y: 357,
                width: 1920,
                height: 1080,
            },
            scale: 1.0,
            monitor: None,
        };
        let json = serde_json::to_value(&geometry).unwrap();
        assert_eq!(json["windowLabel"], "wallpaper");
        assert_eq!(json["rect"]["x"], -1920);
        assert_eq!(json["rect"]["height"], 1080);
        assert!(json["monitor"].is_null());
    }

    #[test]
    fn desktop_icons_serialize_as_names() {
        let names = [
            DesktopIcons::Above,
            DesktopIcons::Covered,
            DesktopIcons::Absent,
            DesktopIcons::Unknown,
        ]
        .map(|icons| serde_json::to_value(icons).unwrap());
        assert_eq!(names, ["above", "covered", "absent", "unknown"]);
    }

    #[test]
    fn desktop_icons_request_deserializes() {
        let request: DesktopIconsRequest = serde_json::from_str(r#"{"visible":false}"#).unwrap();
        assert!(!request.visible);
    }
}
