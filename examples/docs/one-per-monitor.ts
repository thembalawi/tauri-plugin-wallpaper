// Give every monitor a wallpaper window of its own.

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
