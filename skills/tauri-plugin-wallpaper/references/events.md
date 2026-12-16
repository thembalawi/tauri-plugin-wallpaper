# tauri-plugin-wallpaper 5.0.0 events

Each listener takes a handler for the payload and returns `Promise<UnlistenFn>`; `await` it and call the function to stop listening.

Contents: [`wallpaper://attached`](#wallpaperattached), [`wallpaper://detached`](#wallpaperdetached), [`wallpaper://pinned`](#wallpaperpinned), [`wallpaper://unpinned`](#wallpaperunpinned), [`wallpaper://reattached`](#wallpaperreattached), [`wallpaper://occlusion`](#wallpaperocclusion), [`wallpaper://visibility`](#wallpapervisibility), [`wallpaper://lost`](#wallpaperlost), [`wallpaper://attach-failed`](#wallpaperattach-failed), [`wallpaper://shell-restarted`](#wallpapershell-restarted), [`wallpaper://geometry`](#wallpapergeometry).

## `wallpaper://attached`

A window is behind the icons: after `attach`, or after an attach that waited for the desktop layer.

Listener: `onAttached`. Constant: `WallpaperEvent.Attached`. Payload: `WindowEventPayload`.

| Field | Type | Description |
| --- | --- | --- |
| `windowLabel` | `string` | Label of the window the event is about. |

## `wallpaper://detached`

A window left the desktop: after `detach`, or because it was closed.

Listener: `onDetached`. Constant: `WallpaperEvent.Detached`. Payload: `WindowEventPayload`.

| Field | Type | Description |
| --- | --- | --- |
| `windowLabel` | `string` | Label of the window the event is about. |

## `wallpaper://pinned`

A window was pinned with `pin`.

Listener: `onPinned`. Constant: `WallpaperEvent.Pinned`. Payload: `WindowEventPayload`.

| Field | Type | Description |
| --- | --- | --- |
| `windowLabel` | `string` | Label of the window the event is about. |

## `wallpaper://unpinned`

A window was unpinned with `unpin`.

Listener: `onUnpinned`. Constant: `WallpaperEvent.Unpinned`. Payload: `WindowEventPayload`.

| Field | Type | Description |
| --- | --- | --- |
| `windowLabel` | `string` | Label of the window the event is about. |

## `wallpaper://reattached`

A window was re-attached automatically after the desktop recovered, or the icons changed place.

Listener: `onReattached`. Constant: `WallpaperEvent.Reattached`. Payload: `WindowEventPayload`.

| Field | Type | Description |
| --- | --- | --- |
| `windowLabel` | `string` | Label of the window the event is about. |

## `wallpaper://occlusion`

Occlusion state of an attached window changed (requires startOcclusionMonitor).

Listener: `onOcclusionChanged`. Constant: `WallpaperEvent.Occlusion`. Payload: `OcclusionEventPayload`.

| Field | Type | Description |
| --- | --- | --- |
| `windowLabel` | `string` | Label of the attached window. |
| `occluded` | `boolean` | True while something hides the window's monitor; false when it is visible again. |

## `wallpaper://visibility`

Visibility changed on a monitor that holds an attached window.

Listener: `onVisibilityChanged`. Constant: `WallpaperEvent.Visibility`. Payload: `MonitorVisibility`.

| Field | Type | Description |
| --- | --- | --- |
| `monitor` | `string` | The monitor's name, matching the `name` that `availableMonitors()` reports for it. A monitor not yet matched to `availableMonitors()`, or one whose name `availableMonitors()` gives to several monitors, keeps the device name the system reports for it. Either name works as `AttachOptions.monitor`. |
| `windowLabels` | `string[]` | Labels of the attached windows on this monitor. |
| `visible` | `boolean` | True when nothing hides the desktop on this monitor. |
| `reasons` | `VisibilityReason[]` | Conditions on the monitor. `fullscreen`, `covered`, `locked` and `displayOff` hide the wallpaper; `onBattery`, `batterySaver` and `remoteSession` are reported while it stays visible. |

## `wallpaper://lost`

The desktop layer went away and destroyed an attached window: recreate it and attach again.

Listener: `onLost`. Constant: `WallpaperEvent.Lost`. Payload: `LostEventPayload`.

| Field | Type | Description |
| --- | --- | --- |
| `windowLabel` | `string` | Label of the window the desktop destroyed. |
| `cause` | `string` | What took the window: `shellRestarted` (the desktop shell restarted) or `layerRebuilt`. |

## `wallpaper://attach-failed`

An attach that waited for the desktop layer did not complete.

Listener: `onAttachFailed`. Constant: `WallpaperEvent.AttachFailed`. Payload: `AttachFailedEventPayload`.

| Field | Type | Description |
| --- | --- | --- |
| `windowLabel` | `string` | Label of the window that was waiting to attach. |
| `error` | `string` | Why the attach failed. |

## `wallpaper://shell-restarted`

The desktop shell restarted.

Listener: `onShellRestarted`. Constant: `WallpaperEvent.ShellRestarted`. Payload: `ShellRestartedEventPayload`.

| Field | Type | Description |
| --- | --- | --- |
| `crashLoop` | `boolean` | True on a second restart within 30 s; automatic recovery then stops. |

## `wallpaper://geometry`

An attached window's placement or scale changed.

Listener: `onGeometryChanged`. Constant: `WallpaperEvent.Geometry`. Payload: `GeometryEventPayload`.

| Field | Type | Description |
| --- | --- | --- |
| `windowLabel` | `string` | Label of the attached window. |
| `rect` | `ScreenRect` | The window's new screen rect. |
| `scale` | `number` | Physical pixels per logical pixel on the window's monitor. |
| `monitor` | `string \| null` | The monitor's name, matching `availableMonitors()` as in `MonitorVisibility.monitor`. |
