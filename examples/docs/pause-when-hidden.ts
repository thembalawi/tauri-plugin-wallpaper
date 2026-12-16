// Pause the wallpaper's animations while nothing of it can be seen.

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
