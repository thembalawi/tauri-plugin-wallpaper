// Set the desktop's own wallpaper image, and read it back.

import { join, pictureDir } from "@tauri-apps/api/path";
import { detach, getWallpaperImage, isAttached, setWallpaperImage } from "tauri-plugin-wallpaper";

// Changing the image can rebuild the desktop layer, which destroys attached windows: detach first.
if (await isAttached("wallpaper")) {
	await detach("wallpaper");
}

const previous = await getWallpaperImage();
await setWallpaperImage(await join(await pictureDir(), "sunset.jpg"));
console.log(`the wallpaper image was ${previous}`);
