// Build the wallpaper window again when the desktop destroys it.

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
