use std::sync::Arc;

use serde::de::DeserializeOwned;
use tauri::{plugin::PluginApi, AppHandle, Emitter, Manager, Runtime, WebviewWindow};

use crate::models::*;
use crate::platform;
use crate::platform::bridge::Bridge;
use crate::platform::core::{Displays, Host};
use crate::platform::handle::Wayland;
use crate::state::WindowStates;

pub const EVENT_ATTACHED: &str = "wallpaper://attached";
pub const EVENT_DETACHED: &str = "wallpaper://detached";
pub const EVENT_PINNED: &str = "wallpaper://pinned";
pub const EVENT_UNPINNED: &str = "wallpaper://unpinned";
pub const EVENT_REATTACHED: &str = "wallpaper://reattached";
pub const EVENT_OCCLUSION: &str = "wallpaper://occlusion";
pub const EVENT_VISIBILITY: &str = "wallpaper://visibility";
pub const EVENT_LOST: &str = "wallpaper://lost";
pub const EVENT_ATTACH_FAILED: &str = "wallpaper://attach-failed";
pub const EVENT_SHELL_RESTARTED: &str = "wallpaper://shell-restarted";
pub const EVENT_GEOMETRY: &str = "wallpaper://geometry";

pub fn init<R: Runtime, C: DeserializeOwned>(
    app: &AppHandle<R>,
    _api: PluginApi<R, C>,
) -> crate::Result<Wallpaper<R>> {
    let states = Arc::new(WindowStates::default());
    let bridge = Arc::new(Bridge::default());
    let sink_app = app.clone();
    let sink_bridge = Arc::clone(&bridge);
    let sink_states = Arc::clone(&states);
    // A failure here surfaces on the first call as the core's error and in the capabilities; the app itself
    // still starts.
    let started = as_wallpaper::init(move |event: as_wallpaper::Event| {
        sink_bridge.handle(&sink_app, &sink_states, event)
    })
    .is_ok();
    let wayland = Wayland::default();
    wayland.of(app);

    Ok(Wallpaper {
        app: app.clone(),
        states,
        bridge,
        started,
        wayland,
    })
}

pub struct Wallpaper<R: Runtime> {
    app: AppHandle<R>,
    states: Arc<WindowStates>,
    bridge: Arc<Bridge>,
    started: bool,
    wayland: Wayland,
}

impl<R: Runtime> Wallpaper<R> {
    fn get_webview_window(&self, label: &str) -> crate::Result<WebviewWindow<R>> {
        self.app
            .get_webview_window(label)
            .ok_or_else(|| crate::Error::WindowNotFound(label.to_string()))
    }

    fn host(&self) -> Host {
        Host {
            started: self.started,
            wayland: self.wayland.of(&self.app),
        }
    }

    fn read_displays(&self, webview_window: &WebviewWindow<R>) -> tauri::Result<Displays> {
        let displays = Displays::read(&webview_window.available_monitors()?);
        if let Some(names) = displays.event_names() {
            self.bridge.set_monitor_names(names);
        }
        Ok(displays)
    }

    fn emit_window_event(&self, event: &str, label: &str) {
        let _ = self.app.emit(
            event,
            WindowEventPayload {
                window_label: label.to_string(),
            },
        );
    }

    pub fn attach(&self, payload: AttachRequest) -> crate::Result<()> {
        let webview_window = self.get_webview_window(&payload.window_label)?;
        self.attach_window_with(&webview_window, AttachOptions::from(&payload))
    }

    pub fn attach_window(&self, webview_window: &WebviewWindow<R>) -> crate::Result<()> {
        self.attach_window_with(webview_window, AttachOptions::default())
    }

    /// Attaches with explicit options. When the desktop layer is not ready
    /// yet, this returns at once and `wallpaper://attached` or
    /// `wallpaper://attach-failed` follows. `monitor` is a name from
    /// `available_monitors()` or the core's device name for a monitor (as
    /// events carry it when Tauri does not list the monitor); any other
    /// name is `MonitorNotFound`.
    pub fn attach_window_with(
        &self,
        webview_window: &WebviewWindow<R>,
        options: AttachOptions,
    ) -> crate::Result<()> {
        let label = webview_window.label().to_string();
        self.wayland.of(&self.app);
        let displays = self.read_displays(webview_window);
        let device = platform::core::resolve_monitor(displays, &options)?;
        let hwnd = platform::handle::of(webview_window)?;
        self.bridge.remember(hwnd, &label);
        // The stored setInteractive wish is read and used up on the main thread, in order with
        // setInteractive's own dispatch.
        let bridge = Arc::clone(&self.bridge);
        let attached = platform::dispatch(webview_window, move |window| {
            let mut options = options;
            let wished = bridge.apply_interactive(&label, &mut options);
            let attached = platform::core::attach(window, options, device)?;
            if wished {
                bridge.interactive_applied(&label);
            }
            Ok(attached)
        })?;
        if !attached.pending && self.states.set_attached(webview_window.label(), true) {
            self.emit_window_event(EVENT_ATTACHED, webview_window.label());
        }
        Ok(())
    }

    pub fn detach(&self, payload: DetachRequest) -> crate::Result<()> {
        let webview_window = self.get_webview_window(&payload.window_label)?;
        self.detach_window(&webview_window)
    }

    pub fn detach_window(&self, webview_window: &WebviewWindow<R>) -> crate::Result<()> {
        platform::dispatch(webview_window, |window| platform::core::detach(window))?;
        if self.states.set_attached(webview_window.label(), false) {
            self.emit_window_event(EVENT_DETACHED, webview_window.label());
        }
        Ok(())
    }

    pub fn reset(&self) -> crate::Result<()> {
        platform::core::reset()
    }

    pub fn pin(&self, payload: PinRequest) -> crate::Result<()> {
        let webview_window = self.get_webview_window(&payload.window_label)?;
        self.pin_window(&webview_window)
    }

    pub fn pin_window(&self, webview_window: &WebviewWindow<R>) -> crate::Result<()> {
        platform::dispatch(webview_window, |window| platform::core::pin(window))?;
        if self.states.set_pinned(webview_window.label(), true) {
            self.emit_window_event(EVENT_PINNED, webview_window.label());
        }
        Ok(())
    }

    pub fn unpin(&self, payload: UnpinRequest) -> crate::Result<()> {
        let webview_window = self.get_webview_window(&payload.window_label)?;
        self.unpin_window(&webview_window)
    }

    pub fn unpin_window(&self, webview_window: &WebviewWindow<R>) -> crate::Result<()> {
        platform::dispatch(webview_window, |window| platform::core::unpin(window))?;
        if self.states.set_pinned(webview_window.label(), false) {
            self.emit_window_event(EVENT_UNPINNED, webview_window.label());
        }
        Ok(())
    }

    pub fn is_attached(&self, label: &str) -> bool {
        self.states.is_attached(label)
    }

    pub fn is_pinned(&self, label: &str) -> bool {
        self.states.is_pinned(label)
    }

    pub fn set_interactive(&self, payload: InteractiveRequest) -> crate::Result<()> {
        let webview_window = self.get_webview_window(&payload.window_label)?;
        self.set_interactive_window(&webview_window, payload.interactive)
    }

    /// Turns input on or off for a window. For a window that is not
    /// attached, `false` succeeds and `true` applies at its next attach.
    pub fn set_interactive_window(
        &self,
        webview_window: &WebviewWindow<R>,
        interactive: bool,
    ) -> crate::Result<()> {
        // Settled on the main thread, in order with attach's dispatch.
        let bridge = Arc::clone(&self.bridge);
        let label = webview_window.label().to_string();
        platform::dispatch(webview_window, move |window| {
            let result = platform::core::set_interactive(window, interactive);
            bridge.settle_interactive(&label, interactive, result)
        })
    }

    /// Starts emitting `wallpaper://occlusion` events for every attached
    /// window, so frontends can pause rendering while covered. The events
    /// follow the core's visibility: occluded = the window's monitor is not
    /// visible.
    pub fn start_occlusion_monitor(&self) -> crate::Result<()> {
        if !self.capabilities().occlusion {
            return Err(crate::Error::Unsupported {
                feature: "occlusion",
                reason: "occlusion monitoring is not supported on this platform",
            });
        }
        self.bridge.start_occlusion(&self.app);
        Ok(())
    }

    pub fn stop_occlusion_monitor(&self) {
        self.bridge.stop_occlusion();
    }

    /// Wallpaper visibility per monitor, with the labels of the attached
    /// windows on each and the conditions on that monitor. Monitors carry
    /// the names `available_monitors()` gives them.
    pub fn visibility(&self) -> crate::Result<Vec<MonitorVisibility>> {
        if let Some(window) = self.app.webview_windows().into_values().next() {
            let _ = self.read_displays(&window);
        }
        Ok(self.bridge.visibility(as_wallpaper::visibility()))
    }

    pub fn desktop_icons_visible(&self) -> crate::Result<bool> {
        as_wallpaper::desktop_icons_visible().map_err(Into::into)
    }

    /// Shows or hides the desktop icons. Applies asynchronously.
    pub fn set_desktop_icons_visible(&self, visible: bool) -> crate::Result<()> {
        as_wallpaper::set_desktop_icons_visible(visible).map_err(Into::into)
    }

    /// Clears what a detached or closed wallpaper left on the desktop.
    pub fn repaint_desktop(&self) -> crate::Result<()> {
        as_wallpaper::repaint_desktop().map_err(Into::into)
    }

    /// A text dump of the desktop layer, the attached windows and the
    /// monitors, for bug reports.
    pub fn dump_desktop(&self) -> crate::Result<String> {
        Ok(as_wallpaper::dump_desktop())
    }

    /// Sets the OS wallpaper image (the real wallpaper, not a window).
    ///
    /// Detach attached windows first: setting the image can rebuild the
    /// desktop layer, which destroys them and ends in `wallpaper://lost`.
    pub fn set_wallpaper_image(&self, path: &str) -> crate::Result<()> {
        #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
        {
            wallpaper::set_from_path(path)
                .map_err(|error| crate::Error::WallpaperImage(error.to_string()))
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        {
            let _ = path;
            Err(crate::Error::Unsupported {
                feature: "setWallpaperImage",
                reason: "this platform has no desktop wallpaper",
            })
        }
    }

    /// Returns the path/URI of the current OS wallpaper image.
    pub fn get_wallpaper_image(&self) -> crate::Result<String> {
        #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
        {
            wallpaper::get().map_err(|error| crate::Error::WallpaperImage(error.to_string()))
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        {
            Err(crate::Error::Unsupported {
                feature: "getWallpaperImage",
                reason: "this platform has no desktop wallpaper",
            })
        }
    }

    pub fn capabilities(&self) -> Capabilities {
        platform::core::capabilities(self.host())
    }

    pub(crate) fn handle_window_destroyed(&self, label: &str) {
        let was_attached = self.states.is_attached(label);
        self.states.remove(label);
        self.bridge.window_destroyed(label, was_attached);
    }
}
