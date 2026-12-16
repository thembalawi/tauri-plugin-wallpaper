import { beforeEach, describe, expect, it, mock } from "bun:test";
import type { Capabilities, MonitorVisibility } from "../lib/main";

const invokeMock = mock((..._args: unknown[]): Promise<unknown> => Promise.resolve(undefined));
const listenMock = mock((..._args: unknown[]): Promise<() => void> => Promise.resolve(() => {}));

await mock.module("@tauri-apps/api/core", () => ({
	invoke: invokeMock,
}));

await mock.module("@tauri-apps/api/event", () => ({
	listen: listenMock,
}));

await mock.module("@tauri-apps/api/window", () => ({
	getCurrentWindow: () => ({
		label: "current-window",
	}),
}));

const {
	attach,
	capabilities,
	desktopIconsVisible,
	detach,
	dumpDesktop,
	getWallpaperImage,
	isAttached,
	isPinned,
	onAttached,
	onAttachFailed,
	onGeometryChanged,
	onLost,
	onOcclusionChanged,
	onReattached,
	onShellRestarted,
	onVisibilityChanged,
	pin,
	repaintDesktop,
	reset,
	setDesktopIconsVisible,
	setInteractive,
	setWallpaperImage,
	startOcclusionMonitor,
	stopOcclusionMonitor,
	unpin,
	visibility,
	WallpaperEvent,
} = await import("../lib/main");

beforeEach(() => {
	invokeMock.mockClear();
	listenMock.mockClear();
});

describe("attach", () => {
	it("accepts a window label", async () => {
		await attach("wallpaper");
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|attach", {
			payload: {
				windowLabel: "wallpaper",
				forwardMouseInput: false,
				forwardKeyboardInput: false,
				monitor: null,
			},
		});
	});

	it("falls back to the current window label", async () => {
		await attach();
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|attach", {
			payload: {
				windowLabel: "current-window",
				forwardMouseInput: false,
				forwardKeyboardInput: false,
				monitor: null,
			},
		});
	});

	it("accepts an options object", async () => {
		await attach({
			windowLabel: "wallpaper",
			forwardMouseInput: true,
			forwardKeyboardInput: true,
			monitor: "DISPLAY1",
		});
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|attach", {
			payload: {
				windowLabel: "wallpaper",
				forwardMouseInput: true,
				forwardKeyboardInput: true,
				monitor: "DISPLAY1",
			},
		});
	});

	it("uses the current window when options omit the label", async () => {
		await attach({
			forwardMouseInput: true,
		});
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|attach", {
			payload: {
				windowLabel: "current-window",
				forwardMouseInput: true,
				forwardKeyboardInput: false,
				monitor: null,
			},
		});
	});
});

describe("detach", () => {
	it("invokes the detach command with the given window label", async () => {
		await detach("wallpaper");
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|detach", {
			payload: {
				windowLabel: "wallpaper",
			},
		});
	});

	it("falls back to the current window label", async () => {
		await detach();
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|detach", {
			payload: {
				windowLabel: "current-window",
			},
		});
	});
});

describe("reset", () => {
	it("invokes the reset command without a payload", async () => {
		await reset();
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|reset");
	});
});

describe("pin / unpin", () => {
	it("pin invokes with the given window label", async () => {
		await pin("pin");
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|pin", {
			payload: {
				windowLabel: "pin",
			},
		});
	});

	it("pin falls back to the current window label", async () => {
		await pin();
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|pin", {
			payload: {
				windowLabel: "current-window",
			},
		});
	});

	it("unpin invokes with the given window label", async () => {
		await unpin("pin");
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|unpin", {
			payload: {
				windowLabel: "pin",
			},
		});
	});
});

describe("capabilities", () => {
	it("invokes the capabilities command and returns the result", async () => {
		const platformCapabilities = {
			platform: "windows",
			attach: true,
			detach: true,
			reset: true,
			pin: true,
			unpin: true,
			inputForwarding: true,
			interactive: true,
			occlusion: true,
			wallpaperImage: true,
		};
		invokeMock.mockResolvedValueOnce(platformCapabilities);

		await expect(capabilities()).resolves.toEqual(platformCapabilities);
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|capabilities");
	});

	it("passes the optional icon and keyboard fields through", async () => {
		const withLayer: Capabilities = {
			platform: "linux",
			attach: true,
			detach: true,
			reset: true,
			pin: true,
			unpin: true,
			inputForwarding: false,
			interactive: false,
			occlusion: true,
			wallpaperImage: true,
			iconsCovered: true,
			icons: "covered",
			keyboardInput: false,
		};
		invokeMock.mockResolvedValueOnce(withLayer);

		const result = await capabilities();
		expect(result.iconsCovered).toBe(true);
		expect(result.icons).toBe("covered");
		expect(result.keyboardInput).toBe(false);
	});
});

describe("state queries", () => {
	it("isAttached invokes with the given window label", async () => {
		invokeMock.mockResolvedValueOnce(true);
		await expect(isAttached("wallpaper")).resolves.toBe(true);
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|is_attached", {
			payload: {
				windowLabel: "wallpaper",
			},
		});
	});

	it("isPinned falls back to the current window label", async () => {
		invokeMock.mockResolvedValueOnce(false);
		await expect(isPinned()).resolves.toBe(false);
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|is_pinned", {
			payload: {
				windowLabel: "current-window",
			},
		});
	});
});

describe("setInteractive", () => {
	it("invokes with the interactive flag and window label", async () => {
		await setInteractive(true, "wallpaper");
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|set_interactive", {
			payload: {
				windowLabel: "wallpaper",
				interactive: true,
			},
		});
	});

	it("falls back to the current window label", async () => {
		await setInteractive(false);
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|set_interactive", {
			payload: {
				windowLabel: "current-window",
				interactive: false,
			},
		});
	});
});

describe("occlusion monitor", () => {
	it("start and stop invoke their commands", async () => {
		await startOcclusionMonitor();
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|start_occlusion_monitor");

		await stopOcclusionMonitor();
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|stop_occlusion_monitor");
	});
});

describe("wallpaper image", () => {
	it("setWallpaperImage invokes with the path", async () => {
		await setWallpaperImage("C:/images/bg.png");
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|set_wallpaper_image", {
			payload: {
				path: "C:/images/bg.png",
			},
		});
	});

	it("getWallpaperImage returns the current image path", async () => {
		invokeMock.mockResolvedValueOnce("C:/images/current.png");
		await expect(getWallpaperImage()).resolves.toBe("C:/images/current.png");
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|get_wallpaper_image");
	});
});

describe("event helpers", () => {
	it("onAttached subscribes to the attached event and unwraps the payload", async () => {
		const handler = mock();
		await onAttached(handler);
		expect(listenMock).toHaveBeenCalledWith(WallpaperEvent.Attached, expect.any(Function));

		const callback = listenMock.mock.calls[0]?.[1] as (event: unknown) => void;
		callback({
			payload: {
				windowLabel: "wallpaper",
			},
		});
		expect(handler).toHaveBeenCalledWith({
			windowLabel: "wallpaper",
		});
	});

	it("onReattached subscribes to the reattached event", async () => {
		await onReattached(mock());
		expect(listenMock).toHaveBeenCalledWith(WallpaperEvent.Reattached, expect.any(Function));
	});

	it("onOcclusionChanged subscribes to the occlusion event and unwraps the payload", async () => {
		const handler = mock();
		await onOcclusionChanged(handler);
		expect(listenMock).toHaveBeenCalledWith(WallpaperEvent.Occlusion, expect.any(Function));

		const callback = listenMock.mock.calls[0]?.[1] as (event: unknown) => void;
		callback({
			payload: {
				windowLabel: "wallpaper",
				occluded: true,
			},
		});
		expect(handler).toHaveBeenCalledWith({
			windowLabel: "wallpaper",
			occluded: true,
		});
	});
});

describe("desktop commands", () => {
	it("visibility returns the per-monitor list", async () => {
		const list: MonitorVisibility[] = [
			{
				monitor: "\\\\.\\DISPLAY1",
				windowLabels: [
					"wallpaper",
				],
				visible: false,
				reasons: [
					"covered",
				],
			},
		];
		invokeMock.mockResolvedValueOnce(list);
		await expect(visibility()).resolves.toEqual(list);
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|visibility");
	});

	it("desktopIconsVisible invokes without a payload", async () => {
		invokeMock.mockResolvedValueOnce(true);
		await expect(desktopIconsVisible()).resolves.toBe(true);
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|desktop_icons_visible");
	});

	it("setDesktopIconsVisible sends the flag", async () => {
		await setDesktopIconsVisible(false);
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|set_desktop_icons_visible", {
			payload: {
				visible: false,
			},
		});
	});

	it("repaintDesktop and dumpDesktop invoke their commands", async () => {
		await repaintDesktop();
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|repaint_desktop");

		invokeMock.mockResolvedValueOnce("build 26300");
		await expect(dumpDesktop()).resolves.toBe("build 26300");
		expect(invokeMock).toHaveBeenCalledWith("plugin:wallpaper|dump_desktop");
	});
});

describe("new event helpers", () => {
	const cases = [
		{
			subscribe: onVisibilityChanged as (handler: (payload: unknown) => void) => Promise<unknown>,
			event: "wallpaper://visibility",
			payload: {
				monitor: "\\\\.\\DISPLAY1",
				windowLabels: [],
				visible: true,
				reasons: [],
			},
		},
		{
			subscribe: onLost as (handler: (payload: unknown) => void) => Promise<unknown>,
			event: "wallpaper://lost",
			payload: {
				windowLabel: "wallpaper",
				cause: "shellRestarted",
			},
		},
		{
			subscribe: onAttachFailed as (handler: (payload: unknown) => void) => Promise<unknown>,
			event: "wallpaper://attach-failed",
			payload: {
				windowLabel: "wallpaper",
				error: "the desktop layer was not found",
			},
		},
		{
			subscribe: onShellRestarted as (handler: (payload: unknown) => void) => Promise<unknown>,
			event: "wallpaper://shell-restarted",
			payload: {
				crashLoop: false,
			},
		},
		{
			subscribe: onGeometryChanged as (handler: (payload: unknown) => void) => Promise<unknown>,
			event: "wallpaper://geometry",
			payload: {
				windowLabel: "wallpaper",
				rect: {
					x: -1920,
					y: 357,
					width: 1920,
					height: 1080,
				},
				scale: 1,
				monitor: null,
			},
		},
	];

	for (const { subscribe, event, payload } of cases) {
		it(`subscribes to ${event} and unwraps the payload`, async () => {
			const handler = mock();
			await subscribe(handler);
			expect(listenMock).toHaveBeenCalledWith(event, expect.any(Function));

			const callback = listenMock.mock.calls[0]?.[1] as (event: unknown) => void;
			callback({
				payload,
			});
			expect(handler).toHaveBeenCalledWith(payload);
		});
	}

	it("names every event", () => {
		expect(WallpaperEvent).toEqual({
			Attached: "wallpaper://attached",
			Detached: "wallpaper://detached",
			Pinned: "wallpaper://pinned",
			Unpinned: "wallpaper://unpinned",
			Reattached: "wallpaper://reattached",
			Occlusion: "wallpaper://occlusion",
			Visibility: "wallpaper://visibility",
			Lost: "wallpaper://lost",
			AttachFailed: "wallpaper://attach-failed",
			ShellRestarted: "wallpaper://shell-restarted",
			Geometry: "wallpaper://geometry",
		});
	});
});
