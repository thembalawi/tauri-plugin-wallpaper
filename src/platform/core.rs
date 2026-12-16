use std::collections::HashMap;

use as_wallpaper::{
    Icons, InputOptions, Keyboard, Level, Monitor, MonitorSelector, Placement, Rect,
};
use tauri::{Runtime, WebviewWindow};

use super::handle;
use super::input::{Input, Native};
use crate::models::{AttachOptions, Capabilities, DesktopIcons};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TauriMonitor {
    pub name: Option<String>,
    pub rect: Rect,
}

impl From<&tauri::Monitor> for TauriMonitor {
    fn from(monitor: &tauri::Monitor) -> Self {
        let (position, size) = (monitor.position(), monitor.size());
        let length = |value: u32| i32::try_from(value).unwrap_or(i32::MAX);
        Self {
            name: monitor.name().cloned(),
            rect: Rect::new(
                position.x,
                position.y,
                length(size.width),
                length(size.height),
            ),
        }
    }
}

/// Tauri's rect and the core's may round differently when they scale points to pixels.
const TOLERANCE: i64 = 1;

fn distance(a: Rect, b: Rect) -> Option<i64> {
    let edges = [
        i64::from(a.x) - i64::from(b.x),
        i64::from(a.y) - i64::from(b.y),
        i64::from(a.width) - i64::from(b.width),
        i64::from(a.height) - i64::from(b.height),
    ];
    edges
        .iter()
        .all(|edge| edge.abs() <= TOLERANCE)
        .then(|| edges.iter().map(|edge| edge.abs()).sum())
}

/// Whole rects are compared, not a point: on mixed-scale layouts the physical rects of neighbouring displays
/// overlap.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Pairing {
    pairs: Vec<(String, String)>,
    names: Vec<String>,
    devices: Vec<String>,
}

impl Pairing {
    pub fn new(tauri: &[TauriMonitor], core: &[Monitor]) -> Self {
        let mut taken = vec![false; core.len()];
        let mut pairs = Vec::new();
        let mut names = Vec::new();
        for monitor in tauri {
            let Some(name) = &monitor.name else {
                continue;
            };
            names.push(name.clone());
            let best = core
                .iter()
                .enumerate()
                .filter_map(|(index, candidate)| {
                    distance(monitor.rect, candidate.rect).map(|d| (index, candidate, d))
                })
                .min_by_key(|(index, candidate, d)| {
                    (
                        !candidate.device.eq_ignore_ascii_case(name),
                        taken[*index],
                        *d,
                        *index,
                    )
                });
            if let Some((index, candidate, _)) = best {
                taken[index] = true;
                pairs.push((name.clone(), candidate.device.clone()));
            }
        }
        Self {
            pairs,
            names,
            devices: core.iter().map(|monitor| monitor.device.clone()).collect(),
        }
    }

    /// tao names a Mac display by its model number, so two of one model share a name.
    fn is_ambiguous(&self, name: &str) -> bool {
        self.names.iter().filter(|tauri| *tauri == name).count() > 1
    }

    pub fn device(&self, name: &str) -> Option<&str> {
        self.pairs
            .iter()
            .filter(|_| !self.is_ambiguous(name))
            .find(|(tauri, _)| tauri == name)
            .map(|(_, device)| device.as_str())
            .or_else(|| {
                self.devices
                    .iter()
                    .find(|device| device.eq_ignore_ascii_case(name))
                    .map(String::as_str)
            })
    }

    pub fn is_tauri_name(&self, name: &str) -> bool {
        self.names.iter().any(|tauri| tauri == name)
    }

    pub fn tauri_names(&self) -> HashMap<String, String> {
        let mut names = HashMap::new();
        for (tauri, device) in &self.pairs {
            if self.is_ambiguous(tauri) {
                continue;
            }
            names.entry(device.clone()).or_insert_with(|| tauri.clone());
        }
        names
    }
}

#[derive(Debug)]
pub(crate) struct Displays {
    pub pairing: Pairing,
    core_error: Option<as_wallpaper::Error>,
}

impl Displays {
    pub fn read(tauri: &[tauri::Monitor]) -> Self {
        let tauri: Vec<TauriMonitor> = tauri.iter().map(TauriMonitor::from).collect();
        let core = as_wallpaper::monitors();
        Self::from_parts(&tauri, core)
    }

    pub fn from_parts(tauri: &[TauriMonitor], core: as_wallpaper::Result<Vec<Monitor>>) -> Self {
        let (core, core_error) = match core {
            Ok(monitors) => (monitors, None),
            Err(error) => (Vec::new(), Some(error)),
        };
        Self {
            pairing: Pairing::new(tauri, &core),
            core_error,
        }
    }

    pub fn event_names(&self) -> Option<HashMap<String, String>> {
        if self.core_error.is_some() || self.pairing.names.is_empty() {
            return None;
        }
        Some(self.pairing.tauri_names())
    }

    pub fn device(self, name: &str) -> crate::Result<String> {
        if let Some(device) = self.pairing.device(name) {
            return Ok(device.to_string());
        }
        match self.core_error {
            Some(error) if self.pairing.is_tauri_name(name) => Err(error.into()),
            _ => Err(crate::Error::MonitorNotFound(name.to_string())),
        }
    }
}

pub(crate) fn placement(device: Option<&str>) -> Placement {
    match device {
        None => Placement::Keep,
        Some(device) => Placement::Monitor(MonitorSelector::Device(device.to_string())),
    }
}

pub(crate) fn core_options(
    options: &AttachOptions,
    device: Option<&str>,
) -> as_wallpaper::AttachOptions {
    as_wallpaper::AttachOptions {
        placement: placement(device),
        input: InputOptions {
            mouse: options.forward_mouse_input,
            keyboard: options.forward_keyboard_input,
        },
    }
}

pub(crate) fn resolve_monitor(
    displays: tauri::Result<Displays>,
    options: &AttachOptions,
) -> crate::Result<Option<String>> {
    match options.monitor.as_deref() {
        None => Ok(None),
        Some(name) => displays?.device(name).map(Some),
    }
}

pub fn attach<R: Runtime>(
    webview_window: &WebviewWindow<R>,
    options: AttachOptions,
    device: Option<String>,
) -> crate::Result<as_wallpaper::Attached> {
    let hwnd = handle::of(webview_window)?;
    as_wallpaper::attach(hwnd, core_options(&options, device.as_deref())).map_err(|error| {
        match error {
            as_wallpaper::Error::MonitorNotFound => {
                crate::Error::MonitorNotFound(options.monitor.unwrap_or_default())
            }
            other => other.into(),
        }
    })
}

pub fn detach<R: Runtime>(webview_window: &WebviewWindow<R>) -> crate::Result<()> {
    let hwnd = handle::of(webview_window)?;
    match as_wallpaper::detach(hwnd) {
        Ok(()) | Err(as_wallpaper::Error::NotAttached) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

pub fn pin<R: Runtime>(webview_window: &WebviewWindow<R>) -> crate::Result<()> {
    as_wallpaper::set_level(handle::of(webview_window)?, Level::Pinned).map_err(Into::into)
}

pub fn unpin<R: Runtime>(webview_window: &WebviewWindow<R>) -> crate::Result<()> {
    as_wallpaper::set_level(handle::of(webview_window)?, Level::Normal).map_err(Into::into)
}

pub fn reset() -> crate::Result<()> {
    as_wallpaper::repaint_desktop().map_err(Into::into)
}

pub fn set_interactive<R: Runtime>(
    webview_window: &WebviewWindow<R>,
    interactive: bool,
) -> crate::Result<()> {
    let input = InputOptions {
        mouse: interactive,
        keyboard: interactive,
    };
    as_wallpaper::set_input(handle::of(webview_window)?, input).map_err(Into::into)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Host {
    pub started: bool,
    pub wayland: bool,
}

pub fn capabilities(host: Host) -> Capabilities {
    capabilities_from(&as_wallpaper::capabilities(), host, Native::DELIVERS)
}

pub(crate) fn capabilities_from(
    core: &as_wallpaper::Capabilities,
    host: Host,
    delivers: bool,
) -> Capabilities {
    let usable = host.started && !host.wayland;
    let layer = usable && core.supported;
    let input = layer && delivers;
    Capabilities {
        platform: std::env::consts::OS,
        attach: layer,
        detach: layer,
        reset: layer,
        pin: usable,
        unpin: usable,
        input_forwarding: input,
        interactive: input,
        occlusion: usable,
        wallpaper_image: cfg!(any(
            target_os = "windows",
            target_os = "macos",
            target_os = "linux"
        )),
        icons_covered: layer.then_some(core.icons == Icons::Covered),
        icons: layer.then_some(desktop_icons(core.icons)),
        keyboard_input: layer.then_some(input && core.keyboard == Keyboard::Available),
    }
}

fn desktop_icons(icons: Icons) -> DesktopIcons {
    match icons {
        Icons::Above => DesktopIcons::Above,
        Icons::Covered => DesktopIcons::Covered,
        Icons::Absent => DesktopIcons::Absent,
        _ => DesktopIcons::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUNNING: Host = Host {
        started: true,
        wayland: false,
    };

    #[test]
    fn no_monitor_keeps_the_current_rect() {
        let options = core_options(&AttachOptions::default(), None);
        assert_eq!(options.placement, Placement::Keep);
        assert_eq!(options.input, InputOptions::default());
        assert_eq!(
            resolve_monitor(
                Err(tauri::Error::FailedToReceiveMessage),
                &AttachOptions::default()
            )
            .unwrap(),
            None,
            "without a monitor Tauri's list is not needed"
        );
    }

    #[test]
    fn monitor_name_selects_the_device() {
        let options = AttachOptions {
            forward_mouse_input: true,
            forward_keyboard_input: false,
            monitor: Some(r"\\.\DISPLAY2".into()),
        };
        assert_eq!(
            placement(Some(r"\\.\DISPLAY2")),
            Placement::Monitor(MonitorSelector::Device(r"\\.\DISPLAY2".into()))
        );
        let core = core_options(&options, Some(r"\\.\DISPLAY2"));
        assert!(core.input.mouse);
        assert!(!core.input.keyboard);
        assert_eq!(
            core.placement,
            Placement::Monitor(MonitorSelector::Device(r"\\.\DISPLAY2".into()))
        );
    }

    fn tauri(name: &str, x: i32, y: i32, width: i32, height: i32) -> TauriMonitor {
        TauriMonitor {
            name: Some(name.into()),
            rect: Rect::new(x, y, width, height),
        }
    }

    fn core(device: &str, primary: bool, rect: Rect, scale: f32) -> Monitor {
        Monitor {
            device: device.into(),
            primary,
            rect,
            work_area: rect,
            scale,
        }
    }

    fn resolve(tauri: &[TauriMonitor], core: Vec<Monitor>, name: &str) -> crate::Result<String> {
        Displays::from_parts(tauri, Ok(core)).device(name)
    }

    #[test]
    fn a_name_two_monitors_share_names_neither() {
        let left = Rect::new(0, 0, 1920, 1080);
        let right = Rect::new(1920, 0, 1920, 1080);
        let tauri = [
            tauri("Monitor #1234", 0, 0, 1920, 1080),
            tauri("Monitor #1234", 1920, 0, 1920, 1080),
        ];
        let core = vec![
            core("UUID-L", true, left, 1.0),
            core("UUID-R", false, right, 1.0),
        ];
        let displays = Displays::from_parts(&tauri, Ok(core.clone()));
        let names = displays.event_names().unwrap();
        assert!(
            names.is_empty(),
            "both devices keep their own names: {names:?}"
        );
        assert!(matches!(
            resolve(&tauri, core.clone(), "Monitor #1234"),
            Err(crate::Error::MonitorNotFound(_))
        ));
        assert_eq!(resolve(&tauri, core, "UUID-R").unwrap(), "UUID-R");
    }

    #[test]
    fn event_names_are_kept_when_a_list_is_missing() {
        let rect = Rect::new(0, 0, 1920, 1080);
        let tauri = [tauri("DELL", 0, 0, 1920, 1080)];
        let missing_core = Displays::from_parts(&tauri, Err(as_wallpaper::Error::NotInitialized));
        assert!(missing_core.event_names().is_none());
        let no_tauri = Displays::from_parts(&[], Ok(vec![core("HDMI-1", true, rect, 1.0)]));
        assert!(no_tauri.event_names().is_none());
        let both = Displays::from_parts(&tauri, Ok(vec![core("HDMI-1", true, rect, 1.0)]));
        assert_eq!(both.event_names().unwrap()["HDMI-1"], "DELL");
    }

    #[test]
    fn mixed_scale_macos_displays_pair_by_rect_not_by_centre() {
        let retina = Rect::new(0, 0, 2880, 1800);
        let external = Rect::new(1440, 0, 1920, 1080);
        let centre = as_wallpaper::Point { x: 2400, y: 540 };
        assert!(retina.contains(centre), "a centre would pick the primary");

        let tauri = [
            tauri("Built-in Retina Display", 0, 0, 2880, 1800),
            tauri("DELL U2720Q", 1440, 0, 1920, 1080),
        ];
        let core = vec![
            core("37D8832A-2D66-02CA-B9F7-8F30A301B230", true, retina, 2.0),
            core("9A2B7C1E-0F3D-4E55-8C21-6B5D0E9F7A10", false, external, 1.0),
        ];
        assert_eq!(
            resolve(&tauri, core.clone(), "DELL U2720Q").unwrap(),
            "9A2B7C1E-0F3D-4E55-8C21-6B5D0E9F7A10"
        );
        assert_eq!(
            resolve(&tauri, core, "Built-in Retina Display").unwrap(),
            "37D8832A-2D66-02CA-B9F7-8F30A301B230"
        );
    }

    #[test]
    fn windows_names_are_already_the_devices() {
        let tauri = [
            tauri(r"\\.\DISPLAY1", 0, 0, 2560, 1440),
            tauri(r"\\.\DISPLAY2", -1920, 0, 1920, 1080),
        ];
        let core = vec![
            core(r"\\.\DISPLAY1", true, Rect::new(0, 0, 2560, 1440), 1.5),
            core(r"\\.\DISPLAY2", false, Rect::new(-1920, 0, 1920, 1080), 1.0),
        ];
        for name in [r"\\.\DISPLAY1", r"\\.\DISPLAY2"] {
            assert_eq!(resolve(&tauri, core.clone(), name).unwrap(), name);
        }
        let names = Pairing::new(&tauri, &core).tauri_names();
        assert_eq!(names[r"\\.\DISPLAY2"], r"\\.\DISPLAY2");
    }

    #[test]
    fn linux_model_names_map_to_randr_outputs() {
        let tauri = [
            tauri("LG HDR 4K", 2560, 0, 3840, 2160),
            tauri("DELL U2720Q", 0, 0, 2560, 1441),
        ];
        let core = vec![
            core("DP-1", true, Rect::new(0, 0, 2560, 1440), 1.0),
            core("HDMI-1", false, Rect::new(2560, 0, 3840, 2160), 1.0),
        ];
        assert_eq!(
            resolve(&tauri, core.clone(), "DELL U2720Q").unwrap(),
            "DP-1"
        );
        assert_eq!(
            resolve(&tauri, core.clone(), "LG HDR 4K").unwrap(),
            "HDMI-1"
        );
        assert_eq!(resolve(&tauri, core.clone(), "HDMI-1").unwrap(), "HDMI-1");

        let names = Pairing::new(&tauri, &core).tauri_names();
        assert_eq!(names["DP-1"], "DELL U2720Q");
        assert_eq!(names["HDMI-1"], "LG HDR 4K");
    }

    #[test]
    fn a_name_without_a_matching_monitor_is_not_found() {
        let tauri = [
            tauri("DELL U2720Q", 0, 0, 2560, 1440),
            TauriMonitor {
                name: None,
                rect: Rect::new(2560, 0, 1920, 1080),
            },
        ];
        let core = vec![core("DP-1", true, Rect::new(0, 0, 2562, 1440), 1.0)];
        for name in ["DELL U2720Q", "no-such-monitor"] {
            let error = resolve(&tauri, core.clone(), name).unwrap_err();
            assert!(
                matches!(&error, crate::Error::MonitorNotFound(n) if n == name),
                "{error}"
            );
        }
        assert!(Pairing::new(&tauri, &core).tauri_names().is_empty());
    }

    #[test]
    fn a_tauri_name_reports_the_cores_error_when_it_lists_no_monitors() {
        let tauri = [tauri("DELL U2720Q", 0, 0, 2560, 1440)];
        let failed = || Err(as_wallpaper::Error::NotInitialized);
        let error = Displays::from_parts(&tauri, failed())
            .device("DELL U2720Q")
            .unwrap_err();
        assert!(
            matches!(
                error,
                crate::Error::Core(as_wallpaper::Error::NotInitialized)
            ),
            "{error}"
        );
        let error = Displays::from_parts(&tauri, failed())
            .device("no-such-monitor")
            .unwrap_err();
        assert!(matches!(error, crate::Error::MonitorNotFound(_)), "{error}");
    }

    #[test]
    fn ties_are_broken_by_name_then_untaken_then_distance_then_core_order() {
        let rect = Rect::new(0, 0, 1920, 1080);
        let mirrored = [
            tauri("Mirror A", 0, 0, 1920, 1080),
            tauri("Mirror B", 0, 0, 1920, 1080),
        ];
        let core_pair = vec![
            core("UUID-1", true, rect, 1.0),
            core("UUID-2", false, rect, 1.0),
        ];
        let pairing = Pairing::new(&mirrored, &core_pair);
        assert_eq!(pairing.device("Mirror A"), Some("UUID-1"));
        assert_eq!(pairing.device("Mirror B"), Some("UUID-2"));

        let near = vec![
            core("DP-1", true, rect, 1.0),
            core("DP-2", false, Rect::new(1, 0, 1920, 1080), 1.0),
        ];
        let shifted = [tauri("Shifted", 1, 0, 1920, 1080)];
        assert_eq!(
            Pairing::new(&shifted, &near).device("Shifted"),
            Some("DP-2")
        );

        let named = [tauri("DP-1", 1, 0, 1920, 1080)];
        assert_eq!(Pairing::new(&named, &near).device("DP-1"), Some("DP-1"));

        assert_eq!(
            Pairing::new(&mirrored, &core_pair),
            Pairing::new(&mirrored, &core_pair)
        );
    }

    #[test]
    fn capabilities_follow_the_desktop_layer() {
        let mut core = as_wallpaper::Capabilities::default();
        core.build = 26100;
        let without = capabilities_from(&core, RUNNING, true);
        assert!(!without.attach && !without.detach && !without.input_forwarding);
        assert!(without.pin && without.unpin && without.occlusion);
        assert_eq!(
            (without.icons_covered, without.icons, without.keyboard_input),
            (None, None, None)
        );

        core.supported = true;
        core.mode = Some(as_wallpaper::DesktopMode::Raised);
        let with = capabilities_from(&core, RUNNING, true);
        assert!(with.attach && with.detach && with.reset && with.interactive);
        assert_eq!(with.platform, std::env::consts::OS);
    }

    #[test]
    fn icons_and_keyboard_map_from_the_core() {
        let mut core = as_wallpaper::Capabilities::default();
        core.supported = true;
        core.icons = Icons::Covered;
        core.keyboard = Keyboard::Available;
        let caps = capabilities_from(&core, RUNNING, true);
        assert_eq!(
            (caps.icons_covered, caps.icons, caps.keyboard_input),
            (Some(true), Some(DesktopIcons::Covered), Some(true))
        );

        core.icons = Icons::Above;
        core.keyboard = Keyboard::NeedsPermission;
        let caps = capabilities_from(&core, RUNNING, true);
        assert_eq!(
            (caps.icons_covered, caps.icons, caps.keyboard_input),
            (Some(false), Some(DesktopIcons::Above), Some(false))
        );

        core.icons = Icons::Absent;
        let caps = capabilities_from(&core, RUNNING, true);
        assert_eq!(
            (caps.icons_covered, caps.icons),
            (Some(false), Some(DesktopIcons::Absent))
        );
    }

    #[test]
    fn without_input_delivery_input_is_reported_off() {
        let mut core = as_wallpaper::Capabilities::default();
        core.supported = true;
        core.keyboard = Keyboard::Available;
        let caps = capabilities_from(&core, RUNNING, false);
        assert!(caps.attach && caps.pin);
        assert!(!caps.input_forwarding && !caps.interactive);
        assert_eq!(caps.keyboard_input, Some(false));
    }

    #[test]
    fn a_stopped_core_or_wayland_windows_offer_nothing_of_the_core() {
        let mut core = as_wallpaper::Capabilities::default();
        core.supported = true;
        for host in [
            Host {
                started: false,
                wayland: false,
            },
            Host {
                started: true,
                wayland: true,
            },
        ] {
            let caps = capabilities_from(&core, host, true);
            assert!(!caps.attach && !caps.detach && !caps.reset);
            assert!(!caps.pin && !caps.unpin && !caps.occlusion);
            assert!(!caps.input_forwarding && !caps.interactive);
            assert_eq!(
                (caps.icons_covered, caps.icons, caps.keyboard_input),
                (None, None, None)
            );
        }
    }
}
