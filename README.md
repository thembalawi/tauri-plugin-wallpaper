<p align="center">
  <img src="media/logo.svg" alt="tauri-plugin-wallpaper" width="96" height="96">
</p>

# tauri-plugin-wallpaper

A Tauri 2 plugin that makes a window a desktop wallpaper behind the icons, pins windows so they survive Show Desktop, and delivers mouse and keyboard input to wallpapers.

tauri-plugin-wallpaper runs on Windows 10 (22H2) and Windows 11, on Linux desktops with X11 or XWayland, and on macOS.

## Install

```bash
# Rust
cargo add tauri-plugin-wallpaper

# JavaScript/TypeScript
bun add tauri-plugin-wallpaper
```

Requires Tauri 2.13 or newer: the plugin's native web view dependencies have to match the ones Tauri uses. On Tauri 2.12, use `tauri-plugin-wallpaper` 4.1.0; on Tauri 2.11, use 4.0.0.

Keep `@tauri-apps/api` on the minor version of the `tauri` crate (2.13 with Tauri 2.13, 2.14 with Tauri 2.14): `tauri build` stops when the two differ. The package needs `@tauri-apps/api` 2.13 or newer.

A window the plugin cannot take is rejected by `attach` with an error that names the environment variable to start the app with, and `capabilities()` reports `attach: false`.

## Use

### Rust

```rust
use tauri_plugin_wallpaper::{AttachRequest, DetachRequest, PinRequest, UnpinRequest, WallpaperExt};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_wallpaper::init())
        .setup(|app| {
            let handle = app.handle();

            // Wallpaper mode - window goes behind desktop icons
            handle.wallpaper().attach(AttachRequest::new("window_label"))?;
            handle.wallpaper().detach(DetachRequest::new("window_label"))?;
            handle.wallpaper().reset()?;

            // Pin mode - window stays on top, survives Show Desktop
            handle.wallpaper().pin(PinRequest::new("window_label"))?;
            handle.wallpaper().unpin(UnpinRequest::new("window_label"))?;

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
```

### JavaScript/TypeScript

```ts
import {
  attach, detach, reset, pin, unpin, capabilities,
  isAttached, setInteractive, startOcclusionMonitor,
  setWallpaperImage, getWallpaperImage,
  visibility, setDesktopIconsVisible,
  onReattached, onOcclusionChanged, onLost,
} from "tauri-plugin-wallpaper";
import { availableMonitors } from "@tauri-apps/api/window";

// Feature-detect before calling
const caps = await capabilities();
const monitors = await availableMonitors();

// Wallpaper mode - window goes behind desktop icons
if (caps.attach) {
  await attach("window-label");  // or attach() for current window

  // With options: cover a specific monitor, deliver input
  await attach({
    windowLabel: "window-label",
    monitor: monitors[0].name!, // from availableMonitors()
    forwardMouseInput: true,
    forwardKeyboardInput: false,
  });

  await isAttached("window-label"); // true

  // Recoveries are automatic; a desktop that takes the window with it emits lost
  await onReattached(({ windowLabel }) => console.log("re-attached", windowLabel));
  await onLost(({ windowLabel }) => recreateAndAttach(windowLabel));

  // Per-monitor visibility and the desktop icons
  console.log(await visibility());
  await setDesktopIconsVisible(false);

  // Pause rendering while covered by a fullscreen app
  if (caps.occlusion) {
    await startOcclusionMonitor();
    await onOcclusionChanged(({ occluded }) => (occluded ? pauseRendering() : resumeRendering()));
  }

  // Let the user interact with the wallpaper, then send it back
  if (caps.interactive) {
    await setInteractive(true, "window-label");
    await setInteractive(false, "window-label");
  }

  await detach("window-label");
}
await reset(); // repaints the desktop

// Pin mode - window stays on top, survives Show Desktop
if (caps.pin) {
  await pin("window-label");     // or pin() for current window
  await unpin("window-label");
}

// The actual OS wallpaper image.
// Detach first: setting the image can rebuild the desktop layer, which
// destroys attached windows and ends in wallpaper://lost.
if (caps.wallpaperImage) {
  await setWallpaperImage("/path/to/image.png");
  const current = await getWallpaperImage();
}
```

## Features

### Wallpaper mode (attach, detach)

Embed your window **behind desktop icons**: for animated wallpapers, desktop widgets or background apps.

- `attach` - Places window behind desktop icons (wallpaper layer)
- `detach` - Restores window to normal behavior
- `reset` - Repaints the desktop after a detach (same as `repaintDesktop`)

### Pin mode (pin, unpin)

Keep your window **always on top** and make it survive **Show Desktop**: for overlays, sticky notes or always-visible tools.

- `pin` - Window stays on top and ignores Show Desktop
- `unpin` - Restores normal window behavior

### Interactive wallpaper (input)

Wallpaper windows normally receive no input: the desktop layer sits above them. The plugin delivers mouse and keyboard input to attached windows.

- `attach({ forwardMouseInput, forwardKeyboardInput })` - Opt into input at attach time
- `setInteractive` - Turn input on or off for an attached window

### Per-monitor attach

- `attach({ monitor })` - Cover a specific monitor (names from `availableMonitors()`, as the visibility and geometry events report them)

### State and events

- `isAttached` / `isPinned` - Query current state
- Events: `wallpaper://attached`, `detached`, `pinned`, `unpinned`, `reattached`, `occlusion`, `visibility`, `lost`, `attach-failed`, `shell-restarted`, `geometry` (helpers: `onAttached`, `onDetached`, `onPinned`, `onUnpinned`, `onReattached`, `onOcclusionChanged`, `onVisibilityChanged`, `onLost`, `onAttachFailed`, `onShellRestarted`, `onGeometryChanged`)
- When the desktop recovers (unlock, resume, display change, a rebuilt layer, or the icons changing place) attached windows are put back automatically and `wallpaper://reattached` fires. When the desktop shell restarts it destroys the attached windows with it: `wallpaper://lost` fires, and the app recreates the window and attaches again (see [Lost windows](#lost-windows))

### Desktop

- `visibility()` - Per monitor: whether the wallpaper is visible, the attached windows on it, and the conditions on that monitor. `fullscreen`, `covered`, `locked` and `displayOff` hide the wallpaper; `onBattery`, `batterySaver` and `remoteSession` are reported while it stays visible
- `desktopIconsVisible()` / `setDesktopIconsVisible(visible)` - Read or toggle the desktop icons
- `repaintDesktop()` - Clear what a detached or closed wallpaper left on the desktop
- `dumpDesktop()` - A text dump of the desktop layer, the attached windows and the monitors, for bug reports

### Occlusion monitoring

- `startOcclusionMonitor` / `stopOcclusionMonitor` - Emit `wallpaper://occlusion` when an attached window is covered, so you can pause rendering (~0% CPU/GPU while covered). It follows the monitor's visibility: a fullscreen app, a maximised window, a locked session or a display that is off all count

### Wallpaper image

- `setWallpaperImage(path)` / `getWallpaperImage()` - Set/get the actual OS wallpaper image. Detach first: setting the image can rebuild the desktop layer, which destroys attached windows and ends in `wallpaper://lost`

### Capabilities

- `capabilities` - Reports which features are available at runtime, so you can feature-detect instead of catching errors. A call that cannot run rejects with a clear error message
- `icons` - where the desktop icons are relative to an attached wallpaper: `above` it, `covered` (hidden while it is attached) or `absent` from the desktop. `unknown` is a value this version cannot name
- `iconsCovered` - `true` when an attached wallpaper hides the desktop icons, `false` when they show above it or the desktop draws none
- `keyboardInput` - `true` when keys can reach an attached wallpaper; `false` while a system permission is missing or keys cannot reach it

These fields are absent when `attach` is `false`.

## Rendering

**Render with the GPU.** Where `dumpDesktop()` reports `mode: raised`, a window painted without the GPU is not shown. Tauri's web view renders with the GPU, so this holds for every Tauri window; it matters only if you draw into the window natively.

## Permissions

Add to your Tauri capabilities config:

```json
{
  "permissions": [
    "wallpaper:default"
  ]
}
```

See [permissions reference](./permissions/autogenerated/reference.md) for granular permissions.

## How it works

### Wallpaper mode

The shared core [`as-wallpaper`](https://github.com/thembalawi/as-wallpaper) places your window by the real monitor rect, guards its styles so Tauri's show, hide and always-on-top do not knock it off the desktop, and restores it exactly on detach. How a window sits on the desktop depends on the desktop (the example app's status line shows which mode):

- `raised`: the window is a child of the desktop layer, behind the icons and above the wallpaper image.
- `classic`: the window is a child of a separate layer behind the icons.
- `desktopType`: a managed window of the desktop type, on every workspace.
- `desktopLevel`: a window at the desktop window level, on every workspace, below the icons.

The plugin takes the window handle from Tauri's raw window handle and hands it to the core.

### Threads

Window-layer calls (`attach`, `detach`, `pin`, `unpin`) run on the main thread: the plugin dispatches them there. Reads and the desktop calls run on any thread. In `desktopType` mode, `attach`, `detach`, `pin` and `unpin` may wait for a repair the core is running, about 1 s, and `attach` and `detach` for the window manager, up to 3 s in all.

### Pin mode

- The core's pinned level: on top of other windows, and kept through Show Desktop.

### Input

The core mirrors input while the icons sit above the wallpaper, and the plugin delivers it to the page as browser input, on the main thread, one queue per window so order is kept:

- The core only observes the mouse and the keys: it never swallows input, so the desktop and other apps still get it.
- Shortcuts made with the command key are not mirrored, so quit and close shortcuts typed on the desktop never reach the app.

The page gets `:hover`, `mouseenter`/`mouseleave`, clicks with click counts, the wheel and keys, all without focus. Keys arrive after a click on the wallpaper and stop when another window becomes active.

Where the wallpaper covers the icons, the window gets input itself and the flags decide it: mouse off makes it ignore the pointer, keyboard says whether it takes focus.

Right-clicks are delivered as well, so the engine may open its menu on the desktop unless the page calls `preventDefault()` on `contextmenu`.

### Lost windows

When the desktop shell restarts it destroys the desktop layer, and every window attached to it is destroyed with it, as a child window is with its parent. The plugin emits `wallpaper://lost` with the window label and the cause and forgets the window. It never recreates windows itself, because only the app knows how its window was built. Recreate it and attach again:

```ts
import { invoke } from "@tauri-apps/api/core";
import { attach, onLost } from "tauri-plugin-wallpaper";

await onLost(async ({ windowLabel }) => {
  await invoke("recreate_wallpaper"); // your command: WebviewWindowBuilder::from_config(...)
  await attach({ windowLabel, forwardMouseInput: true });
});
```

The example app in [`examples/demo/`](./examples/demo/) does exactly this. Other recoveries (unlock, resume, display changes, a rebuilt layer that kept the window) are automatic and emit `wallpaper://reattached`. A second shell restart within 30 seconds emits `wallpaper://shell-restarted` with `crashLoop: true` and stops automatic recovery.

### Occlusion detection

- Event-driven from the core's visibility scan per monitor: a fullscreen app or presentation, a maximised window or one covering 95% of the work area, a locked session, a display that is off. An attached window is occluded when its monitor is not visible.

## Examples

[`examples/demo/`](./examples/demo/) carries every control of the plugin and recreates its wallpaper window after `wallpaper://lost`. Its status line shows the desktop mode and where the icons sit. It builds on the core [`as-wallpaper`](https://github.com/thembalawi/as-wallpaper) checked out at `../as-wallpaper`. From `examples/demo`, run `bun install`, then `bun run tauri`. It opens real windows and puts one behind your desktop icons.

## Tutorial

A step-by-step walkthrough of every feature (setup, wallpaper mode, per-monitor, interactive wallpapers, pin mode, events, lost windows, visibility, occlusion, wallpaper images, troubleshooting) lives in [TUTORIAL.md](./TUTORIAL.md).

## Use with AI

The plugin has an [Agent Skill](https://agentskills.io): the API of this version, the setup, the permissions, the rules for using it and complete samples, so Claude Code, Cursor, Codex and other agents that read Agent Skills write working code with the plugin. Add it to your project with one command:

```bash
bunx skills add https://mbalawi.com/tauri-plugin-wallpaper
```

[`skills`](https://github.com/vercel-labs/skills) asks which agents get it. The npm package ships the same skill in `skills/tauri-plugin-wallpaper/`. In a project that installs the package, link it from there instead, so the skill follows package updates:

```bash
bunx skills sync
```

## Requirements

Rust 1.93 or newer. Tauri 2.13 or newer.

## Contributing

You need Rust 1.93 or newer with [Tauri's prerequisites](https://v2.tauri.app/start/prerequisites/), Bun, and the core [`as-wallpaper`](https://github.com/thembalawi/as-wallpaper) cloned beside this repository:

```bash
git clone https://github.com/thembalawi/as-wallpaper ../as-wallpaper
bun install
```

These pass before a pull request, and CI runs them too:

```bash
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
bun run typecheck
bun run lint # Oxlint and Oxfmt; bun run fix applies both
bun test
bun run build
```

The example app and the docs samples are crates of their own. In `examples/demo/src-tauri` and `examples/docs`, run `cargo fmt --check` and `cargo clippy -- -D warnings`. In `examples/demo`, run `bunx --bun tsc --noEmit` and `bun run build`.

- Use `bun` and `bunx --bun`, never `node`, `npm` or `npx`.
- A change to how a window becomes or stops being a wallpaper goes to `as-wallpaper`. This repository maps it to Tauri.
- A new command goes into `build.rs`, `permissions/default.toml` and `lib/main.ts` in the same change.
- A behaviour change updates this README and the [tutorial](./TUTORIAL.md) where they mention it, and `CHANGELOG.md` when users see it.
- The support sentence at the top stays as it is. Other docs name no system.
- No automatic test opens a window or changes the desktop.
- One change per pull request. A commit message is one imperative line saying what and why.

## License

MIT. Not affiliated with Tauri or CrabNebula.
