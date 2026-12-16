use std::sync::Arc;

use as_wallpaper::InputEvent;
use tauri::{AppHandle, Runtime};

#[cfg(target_os = "macos")]
mod appkit;
#[cfg(windows)]
mod cdp;
#[cfg(target_os = "linux")]
mod gtk;

#[cfg(any(target_os = "linux", test))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod gdk_map;
#[cfg(any(target_os = "linux", target_os = "macos", test))]
#[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
mod lane;
#[cfg(any(target_os = "linux", target_os = "macos", test))]
#[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
mod mirror;
#[cfg(any(target_os = "macos", test))]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod ns_map;

#[cfg(windows)]
pub(crate) type Native = cdp::Cdp;
#[cfg(target_os = "linux")]
pub(crate) type Native = gtk::Gtk;
#[cfg(target_os = "macos")]
pub(crate) type Native = appkit::AppKit;
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub(crate) type Native = Inert;

/// Called from the core's threads: no method blocks or waits on the main thread.
pub(crate) trait Input: std::fmt::Debug + Default + Send + Sync + 'static {
    const DELIVERS: bool;

    fn push<R: Runtime>(
        self: &Arc<Self>,
        app: &AppHandle<R>,
        hwnd: isize,
        label: &str,
        event: &InputEvent,
    );

    fn clear(&self, hwnd: isize);

    fn forget(&self, hwnd: isize);
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
#[derive(Debug, Default)]
pub(crate) struct Inert;

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
impl Input for Inert {
    const DELIVERS: bool = false;

    fn push<R: Runtime>(
        self: &Arc<Self>,
        _app: &AppHandle<R>,
        _hwnd: isize,
        _label: &str,
        _event: &InputEvent,
    ) {
    }

    fn clear(&self, _hwnd: isize) {}

    fn forget(&self, _hwnd: isize) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_target_delivers_input_where_it_has_a_desktop() {
        let desktop = cfg!(any(windows, target_os = "linux", target_os = "macos"));
        assert_eq!(<Native as Input>::DELIVERS, desktop);
    }
}
