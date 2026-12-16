---
name: tauri-plugin-wallpaper
description: Writes correct Tauri 2 code with tauri-plugin-wallpaper, the plugin that puts a window behind the desktop icons as a live wallpaper. Use when a Tauri app should become a desktop wallpaper or live wallpaper, sit behind the icons on a chosen monitor, take mouse and keyboard input on the desktop, pause while hidden, pin a window above Show Desktop, hide the desktop icons, set the desktop wallpaper image, or recover when the desktop restarts.
license: MIT
---

# tauri-plugin-wallpaper

A Tauri 2 plugin that puts a window behind the desktop icons as the desktop wallpaper, with mouse and keyboard input, visibility events and recovery; it also pins windows above Show Desktop and sets the desktop wallpaper image. This skill describes version 5.0.0; it needs Rust 1.93, Tauri 2.13 and `@tauri-apps/api` 2.13 or newer.

tauri-plugin-wallpaper runs on Windows 10 (22H2) and Windows 11, on Linux desktops with X11 or XWayland, and on macOS.

## Install

```bash
cargo add tauri-plugin-wallpaper
bun add tauri-plugin-wallpaper
```

Run `cargo add` in the app's `src-tauri` folder. Keep `@tauri-apps/api` on the minor version of the app's Tauri crate: the Tauri CLI stops a build when the two differ.

## Minimal setup

All three parts are needed.

1. Register the plugin on the app's `tauri::Builder`:

```rust
tauri::Builder::default()
    .plugin(tauri_plugin_wallpaper::init())
```

2. Grant `wallpaper:default` in a capability file in `src-tauri/capabilities/`; `windows` lists the window labels that call the plugin.

```json
{
	"$schema": "../gen/schemas/desktop-schema.json",
	"identifier": "default",
	"description": "Let the app's windows call the wallpaper plugin.",
	"windows": [
		"main",
		"wallpaper"
	],
	"permissions": [
		"core:default",
		"wallpaper:default"
	]
}
```

3. Make a window the desktop wallpaper, behind the icons.

```ts
import { attach, capabilities } from "tauri-plugin-wallpaper";

const caps = await capabilities();
if (caps.attach) {
	await attach({
		windowLabel: "wallpaper",
		forwardMouseInput: true,
	});
}
```

## Rules

1. **Plugin, permission, package.** Every frontend call rejects unless the Rust builder registers `tauri_plugin_wallpaper::init()` and a capability grants `wallpaper:default` (or the single permissions in references/api.md) to the calling window. Install both the crate and the npm package.
2. **Labels, not window objects.** Every window function takes a window label string; with no argument it acts on the calling window. `attach` also takes options: `attach({ windowLabel, monitor, forwardMouseInput, forwardKeyboardInput })`. Every function returns a Promise: `await` it.
3. **Feature-detect first.** `await capabilities()` before showing wallpaper features: when `attach` is false, hide them instead of letting calls reject. Check `pin`, `interactive`, `occlusion` and `wallpaperImage` before those features; `icons`, `iconsCovered` and `keyboardInput` are absent when `attach` is false. An `attach` error that names an environment variable means the app must be started with that variable.
4. **The wallpaper window.** Configure it with `visible: false`, `decorations: false` and `skipTaskbar: true`, attach it, then `show()` it: a window left hidden stays hidden behind the icons. An attach that has to wait for the desktop returns at once; `onAttached` or `onAttachFailed` follows.
5. **Monitors.** Without `monitor` the window keeps its current rect. `monitor` takes a `name` from `availableMonitors()` (`@tauri-apps/api/window`), or a monitor name from a `wallpaper://visibility` or `wallpaper://geometry` event; an unknown name rejects. One window covers one monitor: for every display, create one window per monitor and attach each (the `one-per-monitor` recipe).
6. **Lost windows.** Every app listens with `onLost`: the desktop destroyed the window, and the plugin never recreates it. Wait until `WebviewWindow.getByLabel(windowLabel)` returns `null`, create the window again and `attach` it (the `recreate-after-lost` recipe). Creating windows from the frontend needs `core:webview:allow-create-webview-window` in the capability; a Rust command that creates the window must be `async`, because a synchronous one can deadlock. `onReattached` needs no action.
7. **Wallpaper image.** `detach` every attached window before `setWallpaperImage`: changing the image can rebuild the desktop layer, which destroys attached windows and ends in `wallpaper://lost` (the `wallpaper-image` recipe).
8. **Pause while hidden.** `onVisibilityChanged` and `visibility()` work at once; `onOcclusionChanged` fires only after `startOcclusionMonitor()`. Pause on `visible: false` or `occluded: true` (the `pause-when-hidden` recipe). Only `fullscreen`, `covered`, `locked` and `displayOff` hide the wallpaper; `onBattery`, `batterySaver` and `remoteSession` are reported while it stays visible.
9. **Input.** No input reaches a wallpaper unless `forwardMouseInput` or `forwardKeyboardInput` is passed to `attach`. `setInteractive(true)` and `setInteractive(false)` turn both on or off; to change only one, attach again with the new flags. The page gets ordinary DOM events; keys arrive only after a click on the wallpaper. Call `preventDefault()` on `contextmenu` in the wallpaper page, or the web view may open its own menu on the desktop.
10. **Listeners and teardown.** Each `on*` helper returns a Promise of an unlisten function: `await` it and call that function when the listener is no longer needed. Closing an attached window needs no `detach`; `wallpaper://detached` fires for it. `setDesktopIconsVisible` changes the user's desktop: keep what `desktopIconsVisible()` returned and restore it on close.

`pin` and `unpin` are for normal windows (on top, kept through Show Desktop), not wallpapers. From Rust, the same calls are on `app.wallpaper()` through `WallpaperExt` (the `rust-setup` recipe); the Rust API is documented on docs.rs.

## Functions

Everything is exported from `tauri-plugin-wallpaper`.

| Function | What it does |
| --- | --- |
| `capabilities()` | Returns which features are available at runtime, so calls that cannot run can be avoided. |
| `attach(windowLabelOrOptions?)` | Attaches a window to the desktop, behind the icons. |
| `detach(windowLabel?)` | Detaches window from the desktop. |
| `reset()` | Repaints the desktop, clearing what a detached wallpaper left behind. |
| `pin(windowLabel?)` | Pins window to stay always on top and survive Show Desktop. |
| `unpin(windowLabel?)` | Unpins window, removing always-on-top and Show Desktop protection. |
| `isAttached(windowLabel?)` | Whether the window is currently attached as wallpaper. |
| `isPinned(windowLabel?)` | Whether the window is currently pinned. |
| `setInteractive(interactive, windowLabel?)` | Makes an attached wallpaper window interactive (or passive again): turns mouse and keyboard delivery on or off while the window stays behind the icons. |
| `startOcclusionMonitor()` | Starts emitting `WallpaperEvent.Occlusion` events for attached windows, so rendering can be paused while covered. |
| `stopOcclusionMonitor()` | Stops occlusion monitoring. |
| `setWallpaperImage(path)` | Sets the OS wallpaper image (the real wallpaper, not a window). |
| `getWallpaperImage()` | Returns the path/URI of the current OS wallpaper image. |
| `visibility()` | Wallpaper visibility per monitor, with the attached windows on each and the conditions on that monitor. |
| `desktopIconsVisible()` | Whether the desktop icons are shown. |
| `setDesktopIconsVisible(visible)` | Shows or hides the desktop icons. |
| `repaintDesktop()` | Repaints the desktop, clearing what a detached or closed wallpaper left behind. |
| `dumpDesktop()` | A text dump of the desktop layer, the attached windows and the monitors, for bug reports. |

## Events

Each listener returns `Promise<UnlistenFn>`; the names are also on `WallpaperEvent`.

| Event | Listener | Payload | When |
| --- | --- | --- | --- |
| `wallpaper://attached` | `onAttached` | `windowLabel` | A window is behind the icons: after `attach`, or after an attach that waited for the desktop layer. |
| `wallpaper://detached` | `onDetached` | `windowLabel` | A window left the desktop: after `detach`, or because it was closed. |
| `wallpaper://pinned` | `onPinned` | `windowLabel` | A window was pinned with `pin`. |
| `wallpaper://unpinned` | `onUnpinned` | `windowLabel` | A window was unpinned with `unpin`. |
| `wallpaper://reattached` | `onReattached` | `windowLabel` | A window was re-attached automatically after the desktop recovered, or the icons changed place. |
| `wallpaper://occlusion` | `onOcclusionChanged` | `windowLabel`, `occluded` | Occlusion state of an attached window changed (requires startOcclusionMonitor). |
| `wallpaper://visibility` | `onVisibilityChanged` | `monitor`, `windowLabels`, `visible`, `reasons` | Visibility changed on a monitor that holds an attached window. |
| `wallpaper://lost` | `onLost` | `windowLabel`, `cause` | The desktop layer went away and destroyed an attached window: recreate it and attach again. |
| `wallpaper://attach-failed` | `onAttachFailed` | `windowLabel`, `error` | An attach that waited for the desktop layer did not complete. |
| `wallpaper://shell-restarted` | `onShellRestarted` | `crashLoop` | The desktop shell restarted. |
| `wallpaper://geometry` | `onGeometryChanged` | `windowLabel`, `rect`, `scale`, `monitor` | An attached window's placement or scale changed. |

## References

- [references/api.md](references/api.md): read for exact signatures, the option and payload types, `Capabilities`, and every permission identifier when a capability lists permissions one by one.
- [references/events.md](references/events.md): read before writing a listener, for each event's payload fields.
- [references/recipes.md](references/recipes.md): read for a complete, compiled sample: `first-wallpaper` (make a window the desktop wallpaper, behind the icons), `hide-icons` (hide the desktop icons while the app runs, and give them back on close), `one-per-monitor` (give every monitor a wallpaper window of its own), `pause-when-hidden` (pause the wallpaper's animations while nothing of it can be seen), `recreate-after-lost` (build the wallpaper window again when the desktop destroys it), `rust-setup` (register the plugin, then attach a window from Rust when the app starts), `wallpaper-image` (set the desktop's own wallpaper image, and read it back), `wallpaper-capability` (let the app's windows call the wallpaper plugin).
