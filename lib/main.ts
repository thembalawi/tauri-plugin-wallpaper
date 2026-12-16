import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow, type WindowLabel } from "@tauri-apps/api/window";

enum Action {
	Attach = "attach",
	Detach = "detach",
	Reset = "reset",
	Pin = "pin",
	Unpin = "unpin",
	Capabilities = "capabilities",
	IsAttached = "is_attached",
	IsPinned = "is_pinned",
	SetInteractive = "set_interactive",
	StartOcclusionMonitor = "start_occlusion_monitor",
	StopOcclusionMonitor = "stop_occlusion_monitor",
	SetWallpaperImage = "set_wallpaper_image",
	GetWallpaperImage = "get_wallpaper_image",
	Visibility = "visibility",
	DesktopIconsVisible = "desktop_icons_visible",
	SetDesktopIconsVisible = "set_desktop_icons_visible",
	RepaintDesktop = "repaint_desktop",
	DumpDesktop = "dump_desktop",
}

const action = (action: Action) => `plugin:wallpaper|${action}`;

const currentLabel = () => getCurrentWindow().label;

/**
 * Where the desktop icons are relative to an attached wallpaper: `above` it, hidden because the wallpaper `covered`
 * the desktop's opaque icon window, or `absent` from this desktop. `unknown` is a value this version cannot name.
 */
export type DesktopIcons = "above" | "covered" | "absent" | "unknown";

/**
 * Which features are available at runtime.
 * Use this to feature-detect instead of relying on rejected promises.
 */
export interface Capabilities {
	/** The current platform name. */
	platform: string;
	/** Whether attaching a window behind desktop icons is available. */
	attach: boolean;
	/** Whether detaching is available. */
	detach: boolean;
	/** Whether repainting the desktop after a detach is available. */
	reset: boolean;
	/** Whether pinning (always-on-top surviving Show Desktop) is available. */
	pin: boolean;
	/** Whether unpinning is available. */
	unpin: boolean;
	/** Whether mouse and keyboard delivery to attached windows is available. */
	inputForwarding: boolean;
	/** Whether setInteractive is available. */
	interactive: boolean;
	/** Whether occlusion monitoring is available. */
	occlusion: boolean;
	/** Whether setting/getting the OS wallpaper image is available. */
	wallpaperImage: boolean;
	/**
	 * True when an attached wallpaper covers the desktop icons (they are hidden
	 * while it is attached); false when the icons show above it or the desktop
	 * draws none. Absent when `attach` is false.
	 */
	iconsCovered?: boolean;
	/** Where the desktop icons are relative to an attached wallpaper. Absent when `attach` is false. */
	icons?: DesktopIcons;
	/**
	 * True when keys can reach an attached wallpaper, so `forwardKeyboardInput`
	 * and {@link setInteractive} have an effect on keys; false when the system
	 * needs a permission the user has not granted yet, or keys cannot reach it.
	 * Absent when `attach` is false.
	 */
	keyboardInput?: boolean;
}

/** Options for {@link attach}. */
export interface AttachOptions {
	/** The window to attach. Defaults to the current window. */
	windowLabel?: WindowLabel;
	/** Deliver mouse input over the desktop to the wallpaper window. */
	forwardMouseInput?: boolean;
	/** Deliver keys to the wallpaper window after a click on it. */
	forwardKeyboardInput?: boolean;
	/**
	 * Name of the monitor to cover: a name from `availableMonitors()`, or a
	 * monitor name from the visibility or geometry event. Defaults to the
	 * current bounds.
	 */
	monitor?: string;
}

/** Payload of attached/detached/pinned/unpinned/reattached events. */
export interface WindowEventPayload {
	/** Label of the window the event is about. */
	windowLabel: string;
}

/** Payload of the occlusion event. */
export interface OcclusionEventPayload {
	/** Label of the attached window. */
	windowLabel: string;
	/** True while something hides the window's monitor; false when it is visible again. */
	occluded: boolean;
}

/** A condition on a monitor; only some of them hide the wallpaper (see {@link MonitorVisibility.reasons}). */
export type VisibilityReason =
	| "fullscreen"
	| "covered"
	| "locked"
	| "displayOff"
	| "onBattery"
	| "batterySaver"
	| "remoteSession";

/** Wallpaper visibility on one monitor: {@link visibility} and the visibility event. */
export interface MonitorVisibility {
	/**
	 * The monitor's name, matching the `name` that `availableMonitors()`
	 * reports for it. A monitor not yet matched to `availableMonitors()`, or
	 * one whose name `availableMonitors()` gives to several monitors, keeps
	 * the device name the system reports for it. Either name works as
	 * {@link AttachOptions.monitor}.
	 */
	monitor: string;
	/** Labels of the attached windows on this monitor. */
	windowLabels: string[];
	/** True when nothing hides the desktop on this monitor. */
	visible: boolean;
	/**
	 * Conditions on the monitor. `fullscreen`, `covered`, `locked` and
	 * `displayOff` hide the wallpaper; `onBattery`, `batterySaver` and
	 * `remoteSession` are reported while it stays visible.
	 */
	reasons: VisibilityReason[];
}

/** Payload of the lost event. */
export interface LostEventPayload {
	/** Label of the window the desktop destroyed. */
	windowLabel: string;
	/** What took the window: `shellRestarted` (the desktop shell restarted) or `layerRebuilt`. */
	cause: string;
}

/** Payload of the attach-failed event. */
export interface AttachFailedEventPayload {
	/** Label of the window that was waiting to attach. */
	windowLabel: string;
	/** Why the attach failed. */
	error: string;
}

/** Payload of the shell-restarted event. */
export interface ShellRestartedEventPayload {
	/** True on a second restart within 30 s; automatic recovery then stops. */
	crashLoop: boolean;
}

/** A screen rectangle in physical pixels. */
export interface ScreenRect {
	/** Left edge. */
	x: number;
	/** Top edge. */
	y: number;
	/** Width in physical pixels. */
	width: number;
	/** Height in physical pixels. */
	height: number;
}

/** Payload of the geometry event. */
export interface GeometryEventPayload {
	/** Label of the attached window. */
	windowLabel: string;
	/** The window's new screen rect. */
	rect: ScreenRect;
	/** Physical pixels per logical pixel on the window's monitor. */
	scale: number;
	/** The monitor's name, matching `availableMonitors()` as in {@link MonitorVisibility.monitor}. */
	monitor: string | null;
}

/** Event names emitted by the plugin. */
export const WallpaperEvent = {
	/** A window is behind the icons: after {@link attach}, or after an attach that waited for the desktop layer. */
	Attached: "wallpaper://attached",
	/** A window left the desktop: after {@link detach}, or because it was closed. */
	Detached: "wallpaper://detached",
	/** A window was pinned with {@link pin}. */
	Pinned: "wallpaper://pinned",
	/** A window was unpinned with {@link unpin}. */
	Unpinned: "wallpaper://unpinned",
	/** A window was re-attached automatically after the desktop recovered, or the icons changed place. */
	Reattached: "wallpaper://reattached",
	/** Occlusion state of an attached window changed (requires startOcclusionMonitor). */
	Occlusion: "wallpaper://occlusion",
	/** Visibility changed on a monitor that holds an attached window. */
	Visibility: "wallpaper://visibility",
	/** The desktop layer went away and destroyed an attached window: recreate it and attach again. */
	Lost: "wallpaper://lost",
	/** An attach that waited for the desktop layer did not complete. */
	AttachFailed: "wallpaper://attach-failed",
	/** The desktop shell restarted. */
	ShellRestarted: "wallpaper://shell-restarted",
	/** An attached window's placement or scale changed. */
	Geometry: "wallpaper://geometry",
} as const;

/**
 * Returns which features are available at runtime, so calls that cannot run can be avoided.
 */
export const capabilities = () => {
	return invoke<Capabilities>(action(Action.Capabilities));
};

/**
 * Attaches a window to the desktop, behind the icons.
 * @param windowLabelOrOptions A window label, an options object, or nothing for the current window.
 */
export const attach = (windowLabelOrOptions?: WindowLabel | AttachOptions) => {
	const options =
		typeof windowLabelOrOptions === "string"
			? {
					windowLabel: windowLabelOrOptions,
				}
			: (windowLabelOrOptions ?? {});

	return invoke(action(Action.Attach), {
		payload: {
			windowLabel: options.windowLabel ?? currentLabel(),
			forwardMouseInput: options.forwardMouseInput ?? false,
			forwardKeyboardInput: options.forwardKeyboardInput ?? false,
			monitor: options.monitor ?? null,
		},
	});
};

/**
 * Detaches window from the desktop.
 * @param windowLabel The window label to detach. If not provided, the current window will be used.
 */
export const detach = (windowLabel?: WindowLabel) => {
	return invoke(action(Action.Detach), {
		payload: {
			windowLabel: windowLabel ?? currentLabel(),
		},
	});
};

/**
 * Repaints the desktop, clearing what a detached wallpaper left behind.
 * Same as {@link repaintDesktop}.
 */
export const reset = () => {
	return invoke(action(Action.Reset));
};

/**
 * Pins window to stay always on top and survive Show Desktop.
 * @param windowLabel The window label to pin. If not provided, the current window will be used.
 */
export const pin = (windowLabel?: WindowLabel) => {
	return invoke(action(Action.Pin), {
		payload: {
			windowLabel: windowLabel ?? currentLabel(),
		},
	});
};

/**
 * Unpins window, removing always-on-top and Show Desktop protection.
 * @param windowLabel The window label to unpin. If not provided, the current window will be used.
 */
export const unpin = (windowLabel?: WindowLabel) => {
	return invoke(action(Action.Unpin), {
		payload: {
			windowLabel: windowLabel ?? currentLabel(),
		},
	});
};

/**
 * Whether the window is currently attached as wallpaper.
 */
export const isAttached = (windowLabel?: WindowLabel) => {
	return invoke<boolean>(action(Action.IsAttached), {
		payload: {
			windowLabel: windowLabel ?? currentLabel(),
		},
	});
};

/**
 * Whether the window is currently pinned.
 */
export const isPinned = (windowLabel?: WindowLabel) => {
	return invoke<boolean>(action(Action.IsPinned), {
		payload: {
			windowLabel: windowLabel ?? currentLabel(),
		},
	});
};

/**
 * Makes an attached wallpaper window interactive (or passive again): turns
 * mouse and keyboard delivery on or off while the window stays behind the
 * icons. On a window that is not attached yet, `true` applies at its next
 * attach and `false` cancels it.
 */
export const setInteractive = (interactive: boolean, windowLabel?: WindowLabel) => {
	return invoke(action(Action.SetInteractive), {
		payload: {
			windowLabel: windowLabel ?? currentLabel(),
			interactive,
		},
	});
};

/**
 * Starts emitting {@link WallpaperEvent.Occlusion} events for attached
 * windows, so rendering can be paused while covered. Follows the monitor's
 * visibility (fullscreen app, maximised window, locked session, display off,
 * ...).
 */
export const startOcclusionMonitor = () => {
	return invoke(action(Action.StartOcclusionMonitor));
};

/**
 * Stops occlusion monitoring.
 */
export const stopOcclusionMonitor = () => {
	return invoke(action(Action.StopOcclusionMonitor));
};

/**
 * Sets the OS wallpaper image (the real wallpaper, not a window).
 *
 * Detach attached windows first: changing the image can rebuild the desktop layer, which destroys attached windows
 * and ends in wallpaper://lost.
 * @param path Absolute path to the image file.
 */
export const setWallpaperImage = (path: string) => {
	return invoke(action(Action.SetWallpaperImage), {
		payload: {
			path,
		},
	});
};

/**
 * Returns the path/URI of the current OS wallpaper image.
 */
export const getWallpaperImage = () => {
	return invoke<string>(action(Action.GetWallpaperImage));
};

/**
 * Wallpaper visibility per monitor, with the attached windows on each and the
 * conditions on that monitor.
 */
export const visibility = () => {
	return invoke<MonitorVisibility[]>(action(Action.Visibility));
};

/**
 * Whether the desktop icons are shown.
 */
export const desktopIconsVisible = () => {
	return invoke<boolean>(action(Action.DesktopIconsVisible));
};

/**
 * Shows or hides the desktop icons. Applies asynchronously.
 */
export const setDesktopIconsVisible = (visible: boolean) => {
	return invoke(action(Action.SetDesktopIconsVisible), {
		payload: {
			visible,
		},
	});
};

/**
 * Repaints the desktop, clearing what a detached or closed wallpaper left behind.
 */
export const repaintDesktop = () => {
	return invoke(action(Action.RepaintDesktop));
};

/**
 * A text dump of the desktop layer, the attached windows and the monitors, for bug reports.
 */
export const dumpDesktop = () => {
	return invoke<string>(action(Action.DumpDesktop));
};

const onWindowEvent = (event: string, handler: (payload: WindowEventPayload) => void) => {
	return listen<WindowEventPayload>(event, (e) => handler(e.payload));
};

/** Listens for windows being attached as wallpaper. */
export const onAttached = (handler: (payload: WindowEventPayload) => void): Promise<UnlistenFn> =>
	onWindowEvent(WallpaperEvent.Attached, handler);

/** Listens for windows being detached. */
export const onDetached = (handler: (payload: WindowEventPayload) => void): Promise<UnlistenFn> =>
	onWindowEvent(WallpaperEvent.Detached, handler);

/** Listens for windows being pinned. */
export const onPinned = (handler: (payload: WindowEventPayload) => void): Promise<UnlistenFn> =>
	onWindowEvent(WallpaperEvent.Pinned, handler);

/** Listens for windows being unpinned. */
export const onUnpinned = (handler: (payload: WindowEventPayload) => void): Promise<UnlistenFn> =>
	onWindowEvent(WallpaperEvent.Unpinned, handler);

/** Listens for automatic re-attachment after the desktop recovered, or the icons changed place. */
export const onReattached = (handler: (payload: WindowEventPayload) => void): Promise<UnlistenFn> =>
	onWindowEvent(WallpaperEvent.Reattached, handler);

/** Listens for occlusion changes (requires {@link startOcclusionMonitor}). */
export const onOcclusionChanged = (handler: (payload: OcclusionEventPayload) => void): Promise<UnlistenFn> =>
	listen<OcclusionEventPayload>(WallpaperEvent.Occlusion, (e) => handler(e.payload));

/** Listens for visibility changes per monitor. */
export const onVisibilityChanged = (handler: (payload: MonitorVisibility) => void): Promise<UnlistenFn> =>
	listen<MonitorVisibility>(WallpaperEvent.Visibility, (e) => handler(e.payload));

/**
 * Listens for attached windows the desktop destroyed (its shell restarted or it
 * rebuilt its layer). The window is gone: recreate it and attach again.
 */
export const onLost = (handler: (payload: LostEventPayload) => void): Promise<UnlistenFn> =>
	listen<LostEventPayload>(WallpaperEvent.Lost, (e) => handler(e.payload));

/** Listens for attaches that waited for the desktop layer and failed. */
export const onAttachFailed = (handler: (payload: AttachFailedEventPayload) => void): Promise<UnlistenFn> =>
	listen<AttachFailedEventPayload>(WallpaperEvent.AttachFailed, (e) => handler(e.payload));

/** Listens for restarts of the desktop shell. */
export const onShellRestarted = (handler: (payload: ShellRestartedEventPayload) => void): Promise<UnlistenFn> =>
	listen<ShellRestartedEventPayload>(WallpaperEvent.ShellRestarted, (e) => handler(e.payload));

/** Listens for placement or scale changes of attached windows. */
export const onGeometryChanged = (handler: (payload: GeometryEventPayload) => void): Promise<UnlistenFn> =>
	listen<GeometryEventPayload>(WallpaperEvent.Geometry, (e) => handler(e.payload));

export default {
	attach,
	detach,
	reset,
	pin,
	unpin,
	capabilities,
	isAttached,
	isPinned,
	setInteractive,
	startOcclusionMonitor,
	stopOcclusionMonitor,
	setWallpaperImage,
	getWallpaperImage,
	visibility,
	desktopIconsVisible,
	setDesktopIconsVisible,
	repaintDesktop,
	dumpDesktop,
	onAttached,
	onDetached,
	onPinned,
	onUnpinned,
	onReattached,
	onOcclusionChanged,
	onVisibilityChanged,
	onLost,
	onAttachFailed,
	onShellRestarted,
	onGeometryChanged,
};
