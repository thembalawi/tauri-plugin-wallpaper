# Tutorial

A practical walkthrough of every feature in `tauri-plugin-wallpaper`. All snippets are TypeScript (frontend); the Rust equivalents are shown where the shape differs.

## Setup

```bash
cargo add tauri-plugin-wallpaper
bun add tauri-plugin-wallpaper
```

Requires Tauri 2.13 or newer (on Tauri 2.12, use plugin 4.1.0; on Tauri 2.11, plugin 4.0.0).

Register the plugin (`src-tauri/src/lib.rs`):

```rust
tauri::Builder::default()
    .plugin(tauri_plugin_wallpaper::init())
    // ...
```

Add the permission to your capabilities file (`src-tauri/capabilities/default.json`):

```json
{
  "permissions": ["wallpaper:default"]
}
```

Recommended config for a window you plan to attach (`tauri.conf.json`):

```json
{
  "label": "wallpaper",
  "url": "wallpaper.html",
  "visible": false,
  "decorations": false,
  "resizable": false,
  "skipTaskbar": true
}
```

Show it after attaching, and size it yourself or use the `monitor` option below.

Where `dumpDesktop()` reports `mode: raised`, the window must render with the GPU: a window painted without it is not shown. Tauri's web view always renders with the GPU, so a normal Tauri page is fine.

A window the plugin cannot take is rejected by `attach` with an error that names the environment variable to start the app with.

## 1. Feature detection — `capabilities()`

Always start here: a feature may not be available in the current session, so check before you call it.

```ts
import { capabilities } from "tauri-plugin-wallpaper";

const caps = await capabilities();
// { platform: "<name>", attach: true, pin: true, inputForwarding: true,
//   interactive: true, occlusion: true, wallpaperImage: true,
//   icons: "above", iconsCovered: false, keyboardInput: true }
// attach, detach, reset, inputForwarding and interactive are false when the
// desktop layer cannot be found (no desktop session) or the plugin cannot take
// the app's windows.

if (!caps.attach) {
  // hide the wallpaper UI instead of letting calls reject
}
```

Three fields describe the desktop, and are absent when `attach` is false:

- `icons`: where the desktop icons are relative to an attached wallpaper: `above` it, `covered` (hidden while it is attached) or `absent` from the desktop.
- `iconsCovered`: `true` when an attached wallpaper hides the desktop icons, `false` when they show above it or the desktop draws none.
- `keyboardInput`: `true` when keys can reach an attached wallpaper; `false` while a system permission is missing or keys cannot reach it.

A call that cannot run rejects with a descriptive error, so feature-detect up front and treat rejections as a backstop.

## 2. Wallpaper mode — `attach` / `detach` / `reset`

Puts a window behind the desktop icons, above the wallpaper image.

```ts
import { attach, detach, reset } from "tauri-plugin-wallpaper";

await attach("wallpaper");   // by label
await attach();              // or the current window

await detach("wallpaper");   // back to a normal window, exactly as before
await reset();               // repaint the desktop (clears any stale frame
                             // after detach); same as repaintDesktop()
```

Rust side:

```rust
use tauri_plugin_wallpaper::{AttachRequest, WallpaperExt};

app.wallpaper().attach(AttachRequest::new("wallpaper"))?;
// or, with a WebviewWindow in hand:
app.wallpaper().attach_window(&window)?;
```

Notes:
- Attaching is idempotent: calling it again on an attached window applies the new options (monitor, input).
- The window renders behind icons, so it receives **no input** by default; see feature 4.
- An attach can wait for the desktop layer (right after login, or while the desktop shell rebuilds it). The call then returns at once and `wallpaper://attached` follows, or `wallpaper://attach-failed` with the error (`onAttachFailed`).
- `attach` and `detach` run on the main thread; the plugin dispatches them there. In `desktopType` mode they may wait for a repair the core is running, about 1 s, and for the window manager, up to 3 s in all.
- Tauri's show, hide and always-on-top keep working on an attached window; it stays on the desktop.

## 3. Per-monitor attach

Cover one specific display instead of wherever the window happens to be:

```ts
import { availableMonitors } from "@tauri-apps/api/window";
import { attach } from "tauri-plugin-wallpaper";

const monitors = await availableMonitors();
await attach({
  windowLabel: "wallpaper",
  monitor: monitors[0].name!,   // a name from availableMonitors()
});
```

An unknown name rejects with `monitor "..." not found`. One window covers one monitor; for a wallpaper on every display, create one window per monitor and attach each.

Notes:
- Monitors at negative coordinates (left of / above the primary) work: windows are placed by each monitor's real rect.
- Without `monitor`, the window keeps the screen rect it had before attaching.
- The window follows its monitor through display and DPI changes; `onGeometryChanged` reports the new rect and scale.

## 4. Interactive wallpaper — input forwarding & `setInteractive`

Opt into input at attach time:

```ts
await attach({
  windowLabel: "wallpaper",
  forwardMouseInput: true,
  forwardKeyboardInput: true,
});
```

How it behaves:
- The mouse reaches the page wherever the desktop is under the cursor and the point is inside the wallpaper. Over another window nothing is delivered.
- The page gets browser input, not script-made events (the web view's own input path): `:hover` styles, `mouseenter`/`mouseleave`, `mousedown`/`mouseup`/`click` with double-click counts, `wheel`, and keys.
- With one wallpaper per monitor, each gets only its own input.
- Keys arrive after a click on the wallpaper and stop when another window becomes active. Desktop shortcuts still reach the desktop as well. Shortcuts made with the command key are not mirrored, so quit and close shortcuts typed on the desktop never reach the app.
- Where the wallpaper covers the icons (`icons: "covered"`), the window gets input itself and the flags decide it: mouse off makes it ignore the pointer, keyboard says whether it takes focus.
- Right-clicks are delivered too, so the web engine may open its browser menu (Back / Refresh / Print …) on the desktop unless your page prevents it: `window.addEventListener("contextmenu", (e) => e.preventDefault())`. Your own `contextmenu` / `mousedown` handlers still fire.

`setInteractive(true)` turns both mouse and keyboard on for an attached window, `setInteractive(false)` turns both off. On a window that is not attached yet, `setInteractive(true)` is kept and turns input on at its next attach, and `setInteractive(false)` succeeds and cancels that. To change one of them, attach again with the new flags.

## 5. Pin mode — `pin` / `unpin`

The opposite trick: keep a window always on top, surviving Show Desktop. Good for overlays, notes, and widgets.

```ts
import { pin, unpin } from "tauri-plugin-wallpaper";

await pin("overlay");
await unpin("overlay");
```

## 6. State queries & events

Ask instead of tracking it yourself:

```ts
import { isAttached, isPinned } from "tauri-plugin-wallpaper";

await isAttached("wallpaper"); // boolean
await isPinned("overlay");
```

Subscribe to lifecycle events (each helper returns an unlisten function):

```ts
import {
  onAttached, onDetached, onPinned, onUnpinned, onReattached,
} from "tauri-plugin-wallpaper";

const unlisten = await onAttached(({ windowLabel }) => {
  console.log(`${windowLabel} is now a wallpaper`);
});
```

`onReattached` fires when the desktop recovered and the plugin put an attached window back (after unlock, resume, a display change, a rebuilt layer that kept the window, or the icons changing place). You don't have to do anything, but it's the right moment to refresh visuals.

## 6b. Lost windows: recreate and attach again

When the desktop shell restarts it destroys the desktop layer and every window attached to it, as a child window is with its parent. The plugin emits `wallpaper://lost` and forgets the window; it never recreates windows itself. Recreate it and attach again:

```ts
import { invoke } from "@tauri-apps/api/core";
import { attach, onLost, onShellRestarted } from "tauri-plugin-wallpaper";

await onLost(async ({ windowLabel, cause }) => {
  // cause: "shellRestarted" or "layerRebuilt"
  await invoke("recreate_wallpaper");
  await attach({ windowLabel, forwardMouseInput: true, forwardKeyboardInput: true });
});

await onShellRestarted(({ crashLoop }) => {
  // crashLoop: a second restart within 30 s; automatic recovery stopped
});
```

The Rust side builds the window again from its config. Make the command `async`: creating a window from a synchronous command can deadlock.

```rust
#[tauri::command]
async fn recreate_wallpaper(app: tauri::AppHandle) -> Result<(), String> {
    let config = app.config().app.windows.iter()
        .find(|w| w.label == "wallpaper").cloned()
        .ok_or("no wallpaper window in tauri.conf.json")?;
    tauri::WebviewWindowBuilder::from_config(&app, &config)
        .map_err(|e| e.to_string())?
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}
```

Tauri may still be removing the old window when the event arrives; retry the command for a moment if the label is still taken. The example app in [`examples/demo/`](./examples/demo/) shows the whole flow.

## 6c. Visibility and the desktop

`visibility()` reports every monitor: whether the wallpaper there is visible, the attached windows on it, and the conditions on that monitor. `onVisibilityChanged` fires when that changes on a monitor that holds a wallpaper.

```ts
import {
  visibility, onVisibilityChanged,
  desktopIconsVisible, setDesktopIconsVisible, repaintDesktop, dumpDesktop,
} from "tauri-plugin-wallpaper";

for (const m of await visibility()) {
  // { monitor: "<the monitor's name>", windowLabels: ["wallpaper"], visible: false, reasons: ["covered"] }
}
await onVisibilityChanged(({ monitor, visible, reasons }) => { /* pause, resume */ });

await setDesktopIconsVisible(!(await desktopIconsVisible())); // toggle the icons
await repaintDesktop();             // clear a stale frame
console.log(await dumpDesktop());   // attach this to bug reports
```

Reasons are conditions on the monitor. These hide the wallpaper (`visible: false`): `fullscreen` (a fullscreen app, game or presentation), `covered` (a window maximised on, or covering 95% of, the monitor), `locked`, `displayOff`. These are reported while it stays visible: `onBattery`, `batterySaver`, `remoteSession`. Which of them pause your wallpaper is your call: on battery, for example, you may want to save power.

## 7. Occlusion monitoring — pause when covered

An animated wallpaper burns CPU/GPU even when a fullscreen app hides it. Opt into occlusion events and pause your render loop:

```ts
import { startOcclusionMonitor, onOcclusionChanged } from "tauri-plugin-wallpaper";

await startOcclusionMonitor();
await onOcclusionChanged(({ windowLabel, occluded }) => {
  occluded ? pauseAnimation() : resumeAnimation();
});
// stopOcclusionMonitor() when you no longer care
```

The event follows the monitor's visibility (6c): occluded means the window's monitor is not visible, for any reason. Starting the monitor emits the current state of every attached window first.

## 8. OS wallpaper image — `setWallpaperImage` / `getWallpaperImage`

Set or read the *actual* wallpaper image (not a window).

**Detach first: setting the image while a window is attached can end in `wallpaper://lost`.** Changing the system wallpaper can rebuild the desktop layer, which destroys every window attached to it. Set the image with no wallpaper window attached.

```ts
import { setWallpaperImage, getWallpaperImage } from "tauri-plugin-wallpaper";

const previous = await getWallpaperImage();      // path/URI of current image
await setWallpaperImage("/path/to/night.png");   // absolute path
// ... later restore:
await setWallpaperImage(previous);
```

A nice pattern: on app exit, detach the wallpaper window first, then set a captured frame of it as the static wallpaper so the desktop doesn't "go blank".

## Troubleshooting

| Symptom | Cause / fix |
|---|---|
| `attach` rejects and names an environment variable | The plugin cannot take the app's windows: start the app with the variable the error names. |
| Input "does nothing" | The desktop must be under the cursor: another window over the wallpaper takes the input. Keys need a click on the wallpaper first. |
| Browser menu (Back / Refresh / Print …) on desktop right-click | Right-clicks reach the webview: `preventDefault()` the `contextmenu` event in your wallpaper page. |
| Build fails with mismatched web view types | Tauri and the plugin use different versions of the web view crates: plugin 5.0+ needs Tauri 2.13 or newer, plugin 4.1.x needs Tauri 2.12, plugin 4.0.x needs Tauri 2.11. |
| Laggy/slow in dev | `tauri dev` is a debug build; test feel with `tauri dev --release` or a built app. |
| Wallpaper gone after the desktop shell crashed | The window was destroyed with the desktop layer: handle `onLost` and recreate it (6b). |
| Stale image after detach | Call `reset()` or `repaintDesktop()`. |
| Nothing visible after attach | The window may be created `visible: false`: call `show()` after attaching. |
| Bug report | Include the output of `dumpDesktop()`. |
