//! A native Wayland window has no handle the core can use: it is refused here with an error that names
//! `GDK_BACKEND=x11`.
//! Whether the app's windows are native Wayland windows is read from a window handle, never from the display
//! handle: on X11 tao opens a new X connection for every display handle and never closes it.

use std::sync::OnceLock;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

pub(crate) const WAYLAND: crate::Error = crate::Error::Unsupported {
    feature: "a native Wayland window",
    reason: "start the app with GDK_BACKEND=x11 so its windows run on XWayland",
};

pub(crate) fn of<R: Runtime>(webview_window: &WebviewWindow<R>) -> crate::Result<isize> {
    let handle = webview_window.window_handle().map_err(tauri::Error::from)?;
    from_raw(handle.as_raw())
}

#[derive(Debug, Default)]
pub(crate) struct Wayland(OnceLock<bool>);

impl Wayland {
    /// Reading a window handle waits on the main thread: never call this from the sink.
    pub fn of<R: Runtime>(&self, app: &AppHandle<R>) -> bool {
        if !cfg!(target_os = "linux") {
            return false;
        }
        self.decide(|| {
            let window = app.webview_windows().into_values().next()?;
            let handle = window.window_handle().ok()?;
            Some(handle.as_raw())
        })
    }

    pub fn decide(&self, read: impl FnOnce() -> Option<RawWindowHandle>) -> bool {
        if let Some(wayland) = self.0.get() {
            return *wayland;
        }
        match read() {
            Some(raw) => *self.0.get_or_init(|| is_wayland(raw)),
            None => false,
        }
    }
}

pub(crate) fn is_wayland(raw: RawWindowHandle) -> bool {
    matches!(raw, RawWindowHandle::Wayland(_))
}

pub(crate) fn from_raw(raw: RawWindowHandle) -> crate::Result<isize> {
    match raw {
        RawWindowHandle::Win32(handle) => Ok(handle.hwnd.get()),
        // An XID has 29 significant bits, so it always fits.
        RawWindowHandle::Xlib(handle) => isize::try_from(handle.window).map_err(|_| INVALID),
        RawWindowHandle::Xcb(handle) => isize::try_from(handle.window.get()).map_err(|_| INVALID),
        RawWindowHandle::AppKit(handle) => Ok(handle.ns_view.as_ptr() as isize),
        RawWindowHandle::Wayland(_) => Err(WAYLAND),
        _ => Err(crate::Error::Unsupported {
            feature: "this kind of window",
            reason: "a wallpaper needs a Win32, X11 or AppKit window",
        }),
    }
}

const INVALID: crate::Error = crate::Error::Unsupported {
    feature: "this X11 window",
    reason: "its ID does not fit a window handle",
};

#[cfg(test)]
mod tests {
    use std::num::{NonZeroIsize, NonZeroU32};
    use std::ptr::NonNull;

    use raw_window_handle::{
        AppKitWindowHandle, WaylandWindowHandle, Win32WindowHandle, XcbWindowHandle,
        XlibWindowHandle,
    };

    use super::*;

    fn pointer(address: usize) -> NonNull<std::ffi::c_void> {
        NonNull::new(address as *mut std::ffi::c_void).unwrap()
    }

    #[test]
    fn win32_is_the_hwnd() {
        let raw = RawWindowHandle::Win32(Win32WindowHandle::new(
            NonZeroIsize::new(0x0004_0A2C).unwrap(),
        ));
        assert_eq!(from_raw(raw).unwrap(), 0x0004_0A2C);
    }

    #[test]
    fn x11_is_the_client_xid() {
        let xlib = RawWindowHandle::Xlib(XlibWindowHandle::new(0x0340_0007));
        assert_eq!(from_raw(xlib).unwrap(), 0x0340_0007);
        let xcb = RawWindowHandle::Xcb(XcbWindowHandle::new(NonZeroU32::new(0x0340_0007).unwrap()));
        assert_eq!(from_raw(xcb).unwrap(), 0x0340_0007);
    }

    #[test]
    fn appkit_is_the_view_pointer() {
        let raw = RawWindowHandle::AppKit(AppKitWindowHandle::new(pointer(0x6000_1234_5600)));
        assert_eq!(from_raw(raw).unwrap(), 0x6000_1234_5600);
    }

    #[test]
    fn wayland_is_refused_with_the_x11_backend_named() {
        let raw = RawWindowHandle::Wayland(WaylandWindowHandle::new(pointer(0x1000)));
        let error = from_raw(raw).unwrap_err();
        assert!(matches!(error, crate::Error::Unsupported { .. }));
        assert!(error.to_string().contains("GDK_BACKEND=x11"), "{error}");
    }

    fn wayland_window() -> RawWindowHandle {
        RawWindowHandle::Wayland(WaylandWindowHandle::new(pointer(0x1000)))
    }

    fn xlib_window() -> RawWindowHandle {
        RawWindowHandle::Xlib(XlibWindowHandle::new(0x0340_0007))
    }

    #[test]
    fn wayland_windows_are_recognised() {
        assert!(is_wayland(wayland_window()));
        assert!(!is_wayland(xlib_window()));
    }

    #[test]
    fn wayland_is_decided_by_the_first_window_and_cached() {
        let wayland = Wayland::default();
        assert!(wayland.decide(|| Some(wayland_window())));
        assert!(wayland.decide(|| panic!("read again")));

        let x11 = Wayland::default();
        assert!(!x11.decide(|| Some(xlib_window())));
        assert!(!x11.decide(|| Some(wayland_window())));
    }

    #[test]
    fn without_a_window_wayland_is_decided_later() {
        let wayland = Wayland::default();
        assert!(!wayland.decide(|| None));
        assert!(wayland.decide(|| Some(wayland_window())), "not cached");
        assert!(wayland.decide(|| None));
    }
}
