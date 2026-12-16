// Hide the desktop icons while the app runs, and give them back on close.

import { getCurrentWindow } from "@tauri-apps/api/window";
import { desktopIconsVisible, setDesktopIconsVisible } from "tauri-plugin-wallpaper";

const shown = await desktopIconsVisible();
await setDesktopIconsVisible(false);

await getCurrentWindow().onCloseRequested(async () => {
	await setDesktopIconsVisible(shown);
});
