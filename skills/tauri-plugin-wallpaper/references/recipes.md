# tauri-plugin-wallpaper 5.0.0 recipes

Complete samples, each compiled against the plugin: TypeScript runs in the web view, Rust in the app, JSON is a capability file.

Contents: [first-wallpaper](#first-wallpaper), [hide-icons](#hide-icons), [one-per-monitor](#one-per-monitor), [pause-when-hidden](#pause-when-hidden), [recreate-after-lost](#recreate-after-lost), [rust-setup](#rust-setup), [wallpaper-image](#wallpaper-image), [wallpaper-capability](#wallpaper-capability).

## first-wallpaper

Make a window the desktop wallpaper, behind the icons.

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

## hide-icons

Hide the desktop icons while the app runs, and give them back on close.

```ts
import { getCurrentWindow } from "@tauri-apps/api/window";
import { desktopIconsVisible, setDesktopIconsVisible } from "tauri-plugin-wallpaper";

const shown = await desktopIconsVisible();
await setDesktopIconsVisible(false);

await getCurrentWindow().onCloseRequested(async () => {
	await setDesktopIconsVisible(shown);
});
```

## one-per-monitor

Give every monitor a wallpaper window of its own.

```ts
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { availableMonitors } from "@tauri-apps/api/window";
import { attach } from "tauri-plugin-wallpaper";

// Creating windows from the frontend needs "core:webview:allow-create-webview-window" in the capability.
const monitors = await availableMonitors();
monitors.forEach((monitor, index) => {
	const label = `wallpaper-${index}`;
	const window = new WebviewWindow(label, {
		url: "wallpaper.html",
		decorations: false,
		skipTaskbar: true,
	});
	void window.once("tauri://created", () =>
		attach({
			windowLabel: label,
			monitor: monitor.name ?? undefined,
		}),
	);
});
```

## pause-when-hidden

Pause the wallpaper's animations while nothing of it can be seen.

```ts
import { getCurrentWindow } from "@tauri-apps/api/window";
import { onVisibilityChanged, visibility } from "tauri-plugin-wallpaper";

const label = getCurrentWindow().label;

function setPaused(paused: boolean): void {
	for (const animation of document.getAnimations()) {
		if (paused) {
			animation.pause();
		} else {
			animation.play();
		}
	}
}

await onVisibilityChanged(({ visible, windowLabels }) => {
	if (windowLabels.includes(label)) {
		setPaused(!visible);
	}
});

const mine = (await visibility()).find((monitor) => monitor.windowLabels.includes(label));
if (mine !== undefined) {
	setPaused(!mine.visible);
}
```

## recreate-after-lost

Build the wallpaper window again when the desktop destroys it.

```ts
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { attach, onLost } from "tauri-plugin-wallpaper";

// Creating windows from the frontend needs "core:webview:allow-create-webview-window" in the capability.
await onLost(async ({ windowLabel, cause }) => {
	console.log(`wallpaper lost: ${cause}`);
	// The old window is destroyed; wait until Tauri has let go of its label.
	while ((await WebviewWindow.getByLabel(windowLabel)) !== null) {
		await new Promise((resolve) => setTimeout(resolve, 200));
	}
	const window = new WebviewWindow(windowLabel, {
		url: "wallpaper.html",
		decorations: false,
		skipTaskbar: true,
	});
	await window.once("tauri://created", () => attach(windowLabel));
});
```

## rust-setup

Register the plugin, then attach a window from Rust when the app starts.

```rust
use tauri::Manager;
use tauri_plugin_wallpaper::{AttachOptions, WallpaperExt};

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_wallpaper::init())
        .setup(|app| {
            if let Some(window) = app.get_webview_window("wallpaper") {
                window.show()?;
                app.wallpaper().attach_window_with(
                    &window,
                    AttachOptions {
                        forward_mouse_input: true,
                        ..AttachOptions::default()
                    },
                )?;
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running the app");
}
```

## wallpaper-image

Set the desktop's own wallpaper image, and read it back.

```ts
import { join, pictureDir } from "@tauri-apps/api/path";
import { detach, getWallpaperImage, isAttached, setWallpaperImage } from "tauri-plugin-wallpaper";

// Changing the image can rebuild the desktop layer, which destroys attached windows: detach first.
if (await isAttached("wallpaper")) {
	await detach("wallpaper");
}

const previous = await getWallpaperImage();
await setWallpaperImage(await join(await pictureDir(), "sunset.jpg"));
console.log(`the wallpaper image was ${previous}`);
```

## wallpaper-capability

Let the app's windows call the wallpaper plugin.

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
