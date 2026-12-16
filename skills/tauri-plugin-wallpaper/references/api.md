# tauri-plugin-wallpaper 5.0.0 API

Everything is exported from `tauri-plugin-wallpaper` and runs in the app's web view. Event payloads are in [events.md](events.md).

## Contents

- [Functions](#functions): `capabilities`, `attach`, `detach`, `reset`, `pin`, `unpin`, `isAttached`, `isPinned`, `setInteractive`, `startOcclusionMonitor`, `stopOcclusionMonitor`, `setWallpaperImage`, `getWallpaperImage`, `visibility`, `desktopIconsVisible`, `setDesktopIconsVisible`, `repaintDesktop`, `dumpDesktop`, `onAttached`, `onDetached`, `onPinned`, `onUnpinned`, `onReattached`, `onOcclusionChanged`, `onVisibilityChanged`, `onLost`, `onAttachFailed`, `onShellRestarted`, `onGeometryChanged`
- [Constants](#constants): `WallpaperEvent`
- [Types](#types): `DesktopIcons`, `Capabilities`, `AttachOptions`, `WindowEventPayload`, `OcclusionEventPayload`, `VisibilityReason`, `MonitorVisibility`, `LostEventPayload`, `AttachFailedEventPayload`, `ShellRestartedEventPayload`, `ScreenRect`, `GeometryEventPayload`
- [Permissions](#permissions)

## Functions

### `capabilities`

```ts
capabilities(): Promise<Capabilities>
```

Returns which features are available at runtime, so calls that cannot run can be avoided.

### `attach`

```ts
attach(windowLabelOrOptions?: WindowLabel | AttachOptions): Promise<unknown>
```

Attaches a window to the desktop, behind the icons.

- `windowLabelOrOptions`: A window label, an options object, or nothing for the current window.

### `detach`

```ts
detach(windowLabel?: WindowLabel): Promise<unknown>
```

Detaches window from the desktop.

- `windowLabel`: The window label to detach. If not provided, the current window will be used.

### `reset`

```ts
reset(): Promise<unknown>
```

Repaints the desktop, clearing what a detached wallpaper left behind.
Same as `repaintDesktop`.

### `pin`

```ts
pin(windowLabel?: WindowLabel): Promise<unknown>
```

Pins window to stay always on top and survive Show Desktop.

- `windowLabel`: The window label to pin. If not provided, the current window will be used.

### `unpin`

```ts
unpin(windowLabel?: WindowLabel): Promise<unknown>
```

Unpins window, removing always-on-top and Show Desktop protection.

- `windowLabel`: The window label to unpin. If not provided, the current window will be used.

### `isAttached`

```ts
isAttached(windowLabel?: WindowLabel): Promise<boolean>
```

Whether the window is currently attached as wallpaper.

### `isPinned`

```ts
isPinned(windowLabel?: WindowLabel): Promise<boolean>
```

Whether the window is currently pinned.

### `setInteractive`

```ts
setInteractive(interactive: boolean, windowLabel?: WindowLabel): Promise<unknown>
```

Makes an attached wallpaper window interactive (or passive again): turns
mouse and keyboard delivery on or off while the window stays behind the
icons. On a window that is not attached yet, `true` applies at its next
attach and `false` cancels it.

### `startOcclusionMonitor`

```ts
startOcclusionMonitor(): Promise<unknown>
```

Starts emitting `WallpaperEvent.Occlusion` events for attached
windows, so rendering can be paused while covered. Follows the monitor's
visibility (fullscreen app, maximised window, locked session, display off,
...).

### `stopOcclusionMonitor`

```ts
stopOcclusionMonitor(): Promise<unknown>
```

Stops occlusion monitoring.

### `setWallpaperImage`

```ts
setWallpaperImage(path: string): Promise<unknown>
```

Sets the OS wallpaper image (the real wallpaper, not a window).

Detach attached windows first: changing the image can rebuild the desktop layer, which destroys attached windows
and ends in wallpaper://lost.

- `path`: Absolute path to the image file.

### `getWallpaperImage`

```ts
getWallpaperImage(): Promise<string>
```

Returns the path/URI of the current OS wallpaper image.

### `visibility`

```ts
visibility(): Promise<MonitorVisibility[]>
```

Wallpaper visibility per monitor, with the attached windows on each and the
conditions on that monitor.

### `desktopIconsVisible`

```ts
desktopIconsVisible(): Promise<boolean>
```

Whether the desktop icons are shown.

### `setDesktopIconsVisible`

```ts
setDesktopIconsVisible(visible: boolean): Promise<unknown>
```

Shows or hides the desktop icons. Applies asynchronously.

### `repaintDesktop`

```ts
repaintDesktop(): Promise<unknown>
```

Repaints the desktop, clearing what a detached or closed wallpaper left behind.

### `dumpDesktop`

```ts
dumpDesktop(): Promise<string>
```

A text dump of the desktop layer, the attached windows and the monitors, for bug reports.

### `onAttached`

```ts
onAttached(handler: (payload: WindowEventPayload) => void): Promise<UnlistenFn>
```

Listens for windows being attached as wallpaper.

### `onDetached`

```ts
onDetached(handler: (payload: WindowEventPayload) => void): Promise<UnlistenFn>
```

Listens for windows being detached.

### `onPinned`

```ts
onPinned(handler: (payload: WindowEventPayload) => void): Promise<UnlistenFn>
```

Listens for windows being pinned.

### `onUnpinned`

```ts
onUnpinned(handler: (payload: WindowEventPayload) => void): Promise<UnlistenFn>
```

Listens for windows being unpinned.

### `onReattached`

```ts
onReattached(handler: (payload: WindowEventPayload) => void): Promise<UnlistenFn>
```

Listens for automatic re-attachment after the desktop recovered, or the icons changed place.

### `onOcclusionChanged`

```ts
onOcclusionChanged(handler: (payload: OcclusionEventPayload) => void): Promise<UnlistenFn>
```

Listens for occlusion changes (requires `startOcclusionMonitor`).

### `onVisibilityChanged`

```ts
onVisibilityChanged(handler: (payload: MonitorVisibility) => void): Promise<UnlistenFn>
```

Listens for visibility changes per monitor.

### `onLost`

```ts
onLost(handler: (payload: LostEventPayload) => void): Promise<UnlistenFn>
```

Listens for attached windows the desktop destroyed (its shell restarted or it
rebuilt its layer). The window is gone: recreate it and attach again.

### `onAttachFailed`

```ts
onAttachFailed(handler: (payload: AttachFailedEventPayload) => void): Promise<UnlistenFn>
```

Listens for attaches that waited for the desktop layer and failed.

### `onShellRestarted`

```ts
onShellRestarted(handler: (payload: ShellRestartedEventPayload) => void): Promise<UnlistenFn>
```

Listens for restarts of the desktop shell.

### `onGeometryChanged`

```ts
onGeometryChanged(handler: (payload: GeometryEventPayload) => void): Promise<UnlistenFn>
```

Listens for placement or scale changes of attached windows.

## Constants

### `WallpaperEvent`

```ts
const WallpaperEvent: { readonly Attached: "wallpaper://attached"; readonly Detached: "wallpaper://detached"; readonly Pinned: "wallpaper://pinned"; readonly Unpinned: "wallpaper://unpinned"; readonly Reattached: "wallpaper://reattached"; readonly Occlusion: "wallpaper://occlusion"; readonly Visibility: "wallpaper://visibility"; readonly Lost: "wallpaper://lost"; readonly AttachFailed: "wallpaper://attach-failed"; readonly ShellRestarted: "wallpaper://shell-restarted"; readonly Geometry: "wallpaper://geometry"; }
```

Event names emitted by the plugin.

## Types

### `DesktopIcons`

Where the desktop icons are relative to an attached wallpaper: `above` it, hidden because the wallpaper `covered`
the desktop's opaque icon window, or `absent` from this desktop. `unknown` is a value this version cannot name.

```ts
type DesktopIcons = "above" | "covered" | "absent" | "unknown";
```

### `Capabilities`

Which features are available at runtime.
Use this to feature-detect instead of relying on rejected promises.

| Field | Type | Description |
| --- | --- | --- |
| `platform` | `string` | The current platform name. |
| `attach` | `boolean` | Whether attaching a window behind desktop icons is available. |
| `detach` | `boolean` | Whether detaching is available. |
| `reset` | `boolean` | Whether repainting the desktop after a detach is available. |
| `pin` | `boolean` | Whether pinning (always-on-top surviving Show Desktop) is available. |
| `unpin` | `boolean` | Whether unpinning is available. |
| `inputForwarding` | `boolean` | Whether mouse and keyboard delivery to attached windows is available. |
| `interactive` | `boolean` | Whether setInteractive is available. |
| `occlusion` | `boolean` | Whether occlusion monitoring is available. |
| `wallpaperImage` | `boolean` | Whether setting/getting the OS wallpaper image is available. |
| `iconsCovered?` | `boolean` | True when an attached wallpaper covers the desktop icons (they are hidden while it is attached); false when the icons show above it or the desktop draws none. Absent when `attach` is false. |
| `icons?` | `DesktopIcons` | Where the desktop icons are relative to an attached wallpaper. Absent when `attach` is false. |
| `keyboardInput?` | `boolean` | True when keys can reach an attached wallpaper, so `forwardKeyboardInput` and `setInteractive` have an effect on keys; false when the system needs a permission the user has not granted yet, or keys cannot reach it. Absent when `attach` is false. |

### `AttachOptions`

Options for `attach`.

| Field | Type | Description |
| --- | --- | --- |
| `windowLabel?` | `WindowLabel` | The window to attach. Defaults to the current window. |
| `forwardMouseInput?` | `boolean` | Deliver mouse input over the desktop to the wallpaper window. |
| `forwardKeyboardInput?` | `boolean` | Deliver keys to the wallpaper window after a click on it. |
| `monitor?` | `string` | Name of the monitor to cover: a name from `availableMonitors()`, or a monitor name from the visibility or geometry event. Defaults to the current bounds. |

### `WindowEventPayload`

Payload of attached/detached/pinned/unpinned/reattached events.

| Field | Type | Description |
| --- | --- | --- |
| `windowLabel` | `string` | Label of the window the event is about. |

### `OcclusionEventPayload`

Payload of the occlusion event.

| Field | Type | Description |
| --- | --- | --- |
| `windowLabel` | `string` | Label of the attached window. |
| `occluded` | `boolean` | True while something hides the window's monitor; false when it is visible again. |

### `VisibilityReason`

A condition on a monitor; only some of them hide the wallpaper (see `MonitorVisibility.reasons`).

```ts
type VisibilityReason = "fullscreen" | "covered" | "locked" | "displayOff" | "onBattery" | "batterySaver" | "remoteSession";
```

### `MonitorVisibility`

Wallpaper visibility on one monitor: `visibility` and the visibility event.

| Field | Type | Description |
| --- | --- | --- |
| `monitor` | `string` | The monitor's name, matching the `name` that `availableMonitors()` reports for it. A monitor not yet matched to `availableMonitors()`, or one whose name `availableMonitors()` gives to several monitors, keeps the device name the system reports for it. Either name works as `AttachOptions.monitor`. |
| `windowLabels` | `string[]` | Labels of the attached windows on this monitor. |
| `visible` | `boolean` | True when nothing hides the desktop on this monitor. |
| `reasons` | `VisibilityReason[]` | Conditions on the monitor. `fullscreen`, `covered`, `locked` and `displayOff` hide the wallpaper; `onBattery`, `batterySaver` and `remoteSession` are reported while it stays visible. |

### `LostEventPayload`

Payload of the lost event.

| Field | Type | Description |
| --- | --- | --- |
| `windowLabel` | `string` | Label of the window the desktop destroyed. |
| `cause` | `string` | What took the window: `shellRestarted` (the desktop shell restarted) or `layerRebuilt`. |

### `AttachFailedEventPayload`

Payload of the attach-failed event.

| Field | Type | Description |
| --- | --- | --- |
| `windowLabel` | `string` | Label of the window that was waiting to attach. |
| `error` | `string` | Why the attach failed. |

### `ShellRestartedEventPayload`

Payload of the shell-restarted event.

| Field | Type | Description |
| --- | --- | --- |
| `crashLoop` | `boolean` | True on a second restart within 30 s; automatic recovery then stops. |

### `ScreenRect`

A screen rectangle in physical pixels.

| Field | Type | Description |
| --- | --- | --- |
| `x` | `number` | Left edge. |
| `y` | `number` | Top edge. |
| `width` | `number` | Width in physical pixels. |
| `height` | `number` | Height in physical pixels. |

### `GeometryEventPayload`

Payload of the geometry event.

| Field | Type | Description |
| --- | --- | --- |
| `windowLabel` | `string` | Label of the attached window. |
| `rect` | `ScreenRect` | The window's new screen rect. |
| `scale` | `number` | Physical pixels per logical pixel on the window's monitor. |
| `monitor` | `string \| null` | The monitor's name, matching `availableMonitors()` as in `MonitorVisibility.monitor`. |

## Permissions

`wallpaper:default`: Default permissions for the plugin. It holds `wallpaper:allow-attach`, `wallpaper:allow-detach`, `wallpaper:allow-reset`, `wallpaper:allow-pin`, `wallpaper:allow-unpin`, `wallpaper:allow-capabilities`, `wallpaper:allow-is-attached`, `wallpaper:allow-is-pinned`, `wallpaper:allow-set-interactive`, `wallpaper:allow-start-occlusion-monitor`, `wallpaper:allow-stop-occlusion-monitor`, `wallpaper:allow-set-wallpaper-image`, `wallpaper:allow-get-wallpaper-image`, `wallpaper:allow-visibility`, `wallpaper:allow-desktop-icons-visible`, `wallpaper:allow-set-desktop-icons-visible`, `wallpaper:allow-repaint-desktop`, `wallpaper:allow-dump-desktop`.

| Command | Allow | Deny |
| --- | --- | --- |
| `attach` | `wallpaper:allow-attach` | `wallpaper:deny-attach` |
| `capabilities` | `wallpaper:allow-capabilities` | `wallpaper:deny-capabilities` |
| `desktop_icons_visible` | `wallpaper:allow-desktop-icons-visible` | `wallpaper:deny-desktop-icons-visible` |
| `detach` | `wallpaper:allow-detach` | `wallpaper:deny-detach` |
| `dump_desktop` | `wallpaper:allow-dump-desktop` | `wallpaper:deny-dump-desktop` |
| `get_wallpaper_image` | `wallpaper:allow-get-wallpaper-image` | `wallpaper:deny-get-wallpaper-image` |
| `is_attached` | `wallpaper:allow-is-attached` | `wallpaper:deny-is-attached` |
| `is_pinned` | `wallpaper:allow-is-pinned` | `wallpaper:deny-is-pinned` |
| `pin` | `wallpaper:allow-pin` | `wallpaper:deny-pin` |
| `repaint_desktop` | `wallpaper:allow-repaint-desktop` | `wallpaper:deny-repaint-desktop` |
| `reset` | `wallpaper:allow-reset` | `wallpaper:deny-reset` |
| `set_desktop_icons_visible` | `wallpaper:allow-set-desktop-icons-visible` | `wallpaper:deny-set-desktop-icons-visible` |
| `set_interactive` | `wallpaper:allow-set-interactive` | `wallpaper:deny-set-interactive` |
| `set_wallpaper_image` | `wallpaper:allow-set-wallpaper-image` | `wallpaper:deny-set-wallpaper-image` |
| `start_occlusion_monitor` | `wallpaper:allow-start-occlusion-monitor` | `wallpaper:deny-start-occlusion-monitor` |
| `stop_occlusion_monitor` | `wallpaper:allow-stop-occlusion-monitor` | `wallpaper:deny-stop-occlusion-monitor` |
| `unpin` | `wallpaper:allow-unpin` | `wallpaper:deny-unpin` |
| `visibility` | `wallpaper:allow-visibility` | `wallpaper:deny-visibility` |
