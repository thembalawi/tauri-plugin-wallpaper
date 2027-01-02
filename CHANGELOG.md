# Changelog

All notable changes to tauri-plugin-wallpaper are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com); versions follow
[SemVer](https://semver.org).

The release workflow creates a GitHub Release for each version it publishes; a version published by hand is tagged by hand.

## 5.0.1 - 2027-01-02

- Windows: a wallpaper no longer counts as hidden by a fullscreen app when Windows only reports one, as it does for overlays and its own fullscreen surfaces, and for a while after they close. The window in front must fill its monitor.
- Built on `as-wallpaper` 1.0.1.

## 5.0.0 - 2026-12-16

- Requires Tauri 2.13 or newer: Tauri 2.13 moved to new releases of the native web view crates, and the plugin's have to match the ones Tauri uses. On Tauri 2.12, stay on 4.1.0.
- The plugin is one adapter on the Rust core `as-wallpaper`, shared with `electron-as-wallpaper`. The core handles the raised and the classic desktop, a managed window of the desktop type on every workspace, and a window at the desktop window level on every workspace; it places the window by the real monitor rect and keeps it on the desktop through Tauri's show, hide and always-on-top.
- The window handle comes from Tauri's raw window handle. `attach`, `detach`, `pin` and `unpin` run on the main thread; the plugin dispatches them there. Where a window manager owns the desktop layer they may wait for a repair the core is running, about 1 s, and `attach` and `detach` for the window manager, up to 3 s in all.
- A window whose raw handle the core cannot take is refused with an error that names the `GDK_BACKEND` value to start the app with, and `capabilities()` reports `attach: false`.
- Mouse and keyboard input reach an attached window as browser input: `:hover`, `mouseenter` and `mouseleave`, clicks with click counts, the wheel and keys, without focus. Each webview engine gets the input through its own delivery path, one queue per window so order is kept, on the main thread: Chrome DevTools Protocol calls, synthesised GdkEvents or synthesised NSEvents. Keys pressed while the command modifier is held are not mirrored. Keys arrive after a click on the wallpaper and stop when another window becomes active. Where the wallpaper covers the icons, the window gets input itself.
- `setInteractive(true)` on a window that is not attached yet turns input on at its next attach; `setInteractive(false)` cancels that.
- When the desktop shell restarts, attached windows are destroyed with the desktop: the new event `wallpaper://lost` (`onLost`) names the window, and the app recreates it and attaches again. 4.x tried to re-attach them. Unlock, resume, display changes, a rebuilt desktop layer and the icons changing place still put windows back automatically, with `wallpaper://reattached`.
- New events: `wallpaper://lost`, `wallpaper://attach-failed`, `wallpaper://shell-restarted`, `wallpaper://geometry` and `wallpaper://visibility`, with the helpers `onLost`, `onAttachFailed`, `onShellRestarted`, `onGeometryChanged` and `onVisibilityChanged`.
- New commands: `visibility()` (per monitor: visible or not, the attached windows, and why), `desktopIconsVisible()`, `setDesktopIconsVisible(visible)`, `repaintDesktop()` and `dumpDesktop()` (a text dump for bug reports). Add their permissions if you list permissions one by one; `wallpaper:default` includes them.
- `wallpaper://occlusion` follows the monitor's visibility: a fullscreen app, a maximised window, a locked session or a display that is off.
- `reset()` repaints the desktop. It no longer resets the system wallpaper setting, which on the raised desktop destroys the desktop layer the wallpaper sits on.
- An attach that has to wait for the desktop layer (right after login, or while the desktop rebuilds it) returns at once and is followed by `wallpaper://attached` or `wallpaper://attach-failed`.
- `attach({ monitor })` takes a name from `availableMonitors()` or the device name the core reports; `wallpaper://visibility` and `wallpaper://geometry` name a monitor as `availableMonitors()` does, and keep the device name for a monitor `availableMonitors()` does not name uniquely.
- `capabilities()` reports `inputForwarding` and `interactive` as `true` only where the webview's input delivery exists, and `attach`, `detach` and `reset` only where the core can start, can take the window and found a desktop layer.
- `Capabilities` gains `icons` (where the desktop icons are relative to an attached wallpaper: `above`, `covered` or `absent`, the values `electron-as-wallpaper` reports), `iconsCovered` (an attached wallpaper hides the desktop icons) and `keyboardInput` (keys can reach an attached wallpaper; false while a permission the system asks for is missing). All three are absent when `attach` is false.
- Rust: `Error` replaces the platform-specific variants with `Error::Core`, and `AttachOptions` takes `monitor: Option<String>` instead of `monitor_rect`.
- The example app's status line shows the desktop mode and where the icons sit.
- npm: the package ships an Agent Skill in `skills/tauri-plugin-wallpaper/`, generated from the API reference, the permissions and the samples, so AI assistants that read Agent Skills write working code with the plugin.
- npm: the package is ESM with an `exports` map (`dist/main.js`, `dist/main.d.ts`); deep imports into `dist/` no longer resolve.
- npm: the peer `@tauri-apps/api` is `^2.13.0`, the minor of the `tauri` crate the plugin needs. Keep the two on the same minor: `tauri build` stops when they differ.
