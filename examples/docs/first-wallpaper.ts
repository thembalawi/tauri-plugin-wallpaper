// Make a window the desktop wallpaper, behind the icons.

import { attach, capabilities } from "tauri-plugin-wallpaper";

const caps = await capabilities();
if (caps.attach) {
	await attach({
		windowLabel: "wallpaper",
		forwardMouseInput: true,
	});
}
