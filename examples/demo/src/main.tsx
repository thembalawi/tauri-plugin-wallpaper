import "./main.css";

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { availableMonitors, type Monitor, primaryMonitor } from "@tauri-apps/api/window";
import React, { useCallback, useEffect, useRef, useState } from "react";
import ReactDOM from "react-dom/client";
import * as wallpaper from "tauri-plugin-wallpaper";
import { type AttachOptions, type MonitorVisibility, WallpaperEvent } from "tauri-plugin-wallpaper";

const WALLPAPER = "wallpaper";

const LOGGED = [
	WallpaperEvent.Attached,
	WallpaperEvent.Detached,
	WallpaperEvent.Lost,
	WallpaperEvent.AttachFailed,
	WallpaperEvent.Visibility,
	WallpaperEvent.Geometry,
	WallpaperEvent.ShellRestarted,
	WallpaperEvent.Reattached,
	WallpaperEvent.Occlusion,
];

const LAYER_EVENTS: string[] = [
	WallpaperEvent.Lost,
	WallpaperEvent.ShellRestarted,
	WallpaperEvent.Reattached,
];

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

interface Choice {
	value: string;
	label: string;
}

const readDesktop = async () => {
	try {
		const caps = await wallpaper.capabilities();
		if (!caps.attach) {
			return "unknown";
		}
		if (caps.platform === "linux") {
			return "desktopType";
		}
		if (caps.platform === "macos") {
			return "desktopLevel";
		}
		const dump = await wallpaper.dumpDesktop();
		return /^mode: (raised|classic)/m.exec(dump)?.[1] ?? "unknown";
	} catch {
		return "unknown";
	}
};

const App = () => {
	const [status, setStatus] = useState("");
	const [choices, setChoices] = useState<Choice[]>([]);
	const [placement, setPlacement] = useState("keep");
	const [mouse, setMouse] = useState(true);
	const [keyboard, setKeyboard] = useState(true);
	const [rows, setRows] = useState<MonitorVisibility[]>([]);
	const [log, setLog] = useState("");
	const [imagePath, setImagePath] = useState("");
	const [occlusion, setOcclusion] = useState(false);

	const logRef = useRef<HTMLDivElement>(null);
	const monitors = useRef<Monitor[]>([]);
	const primaryName = useRef<string | null>(null);
	const desktop = useRef("unknown");
	const lastOptions = useRef<AttachOptions | null>(null);
	const wanted = useRef(false);

	const note = useCallback((line: string) => {
		setLog((text) => `${text}${line}\n`);
	}, []);

	const fail = useCallback(
		(action: string, error: unknown) => {
			note(
				`error: ${JSON.stringify({
					action,
					message: String(error),
				})}`,
			);
		},
		[
			note,
		],
	);

	const refresh = useCallback(async () => {
		const [list, primary] = await Promise.all([
			availableMonitors().catch(() => [] as Monitor[]),
			primaryMonitor().catch(() => null),
		]);
		monitors.current = list;
		primaryName.current = primary?.name ?? null;
		setChoices([
			{
				value: "keep",
				label: "keep (current rect)",
			},
			{
				value: "primary",
				label: "primary monitor",
			},
			...list.map((m, i) => ({
				value: String(i),
				label: `#${i} ${m.name ?? "?"} ${m.size.width}x${m.size.height} at ${m.position.x},${m.position.y} x${m.scaleFactor}${
					m.name !== null && m.name === primary?.name ? " (primary)" : ""
				}`,
			})),
		]);

		const [attached, pinned, exists, icons, visibility, caps] = await Promise.all([
			wallpaper.isAttached(WALLPAPER).catch(() => false),
			wallpaper.isPinned(WALLPAPER).catch(() => false),
			WebviewWindow.getByLabel(WALLPAPER)
				.then((window) => window !== null)
				.catch(() => false),
			wallpaper.desktopIconsVisible().catch(() => null),
			wallpaper.visibility().catch(() => [] as MonitorVisibility[]),
			wallpaper.capabilities().catch(() => null),
		]);
		setRows(visibility);
		if (desktop.current === "unknown") {
			desktop.current = await readDesktop();
		}
		const level = exists ? (pinned ? "pinned" : "normal") : "-";
		const shown = icons === null ? "unknown" : icons ? "shown" : "hidden";
		const relation = caps?.icons ?? "unknown";
		setStatus(
			`attached: ${attached ? "yes" : "no"}  level: ${level}  icons: ${shown}  desktop: ${desktop.current}, icons ${relation}`,
		);
	}, []);

	const act = useCallback(
		async (action: string, task: () => Promise<unknown>) => {
			try {
				await task();
				return true;
			} catch (error) {
				fail(action, error);
				return false;
			} finally {
				await refresh();
			}
		},
		[
			fail,
			refresh,
		],
	);

	const attachWith = useCallback((options: AttachOptions) => {
		lastOptions.current = options;
		wanted.current = true;
		return wallpaper.attach(options);
	}, []);

	// Tauri may still be removing the old window, so retry for a moment.
	const recreate = useCallback(
		async (cause: string) => {
			const options = lastOptions.current;
			if (!wanted.current || !options) {
				return;
			}
			for (let attempt = 1; ; attempt++) {
				try {
					await invoke("recreate_wallpaper");
					break;
				} catch (error) {
					if (attempt === 10) {
						fail("recreate", error);
						return;
					}
					await sleep(500);
				}
			}
			try {
				await attachWith(options);
				note(
					`recreated: ${JSON.stringify({
						cause,
					})}`,
				);
			} catch (error) {
				fail("recreate", error);
			}
			await refresh();
		},
		[
			attachWith,
			fail,
			note,
			refresh,
		],
	);

	useEffect(() => {
		void readDesktop().then((text) => {
			desktop.current = text;
			return refresh();
		});
		const poll = setInterval(refresh, 2000);

		const unlisteners = LOGGED.map((event) =>
			listen<Record<string, unknown>>(event, async ({ payload }) => {
				note(`${event.replace("wallpaper://", "")}: ${JSON.stringify(payload)}`);
				if (LAYER_EVENTS.includes(event)) {
					desktop.current = await readDesktop();
				}
				if (event === WallpaperEvent.Lost && payload.windowLabel === WALLPAPER) {
					await recreate(String(payload.cause));
				}
				await refresh();
			}),
		);

		return () => {
			clearInterval(poll);
			for (const unlisten of unlisteners) {
				unlisten.then((fn) => fn()).catch(() => {});
			}
		};
	}, [
		note,
		recreate,
		refresh,
	]);

	useEffect(() => {
		if (log && logRef.current) {
			logRef.current.scrollTop = logRef.current.scrollHeight;
		}
	}, [
		log,
	]);

	const monitorName = () => {
		if (placement === "keep") {
			return;
		}
		if (placement === "primary") {
			return primaryName.current ?? undefined;
		}
		return monitors.current[Number(placement)]?.name ?? undefined;
	};

	const attach = () =>
		act("attach", () =>
			attachWith({
				windowLabel: WALLPAPER,
				forwardMouseInput: mouse,
				forwardKeyboardInput: keyboard,
				monitor: monitorName(),
			}),
		);

	const detach = () =>
		act("detach", () => {
			wanted.current = false;
			return wallpaper.detach(WALLPAPER);
		});

	// Tauri turns both flags on or off with setInteractive; one alone needs a re-attach.
	const changeInput = (nextMouse: boolean, nextKeyboard: boolean) => {
		setMouse(nextMouse);
		setKeyboard(nextKeyboard);
		const last = lastOptions.current;
		if (last) {
			lastOptions.current = {
				...last,
				forwardMouseInput: nextMouse,
				forwardKeyboardInput: nextKeyboard,
			};
		}
		return act("input", async () => {
			if (!(await wallpaper.isAttached(WALLPAPER))) {
				return;
			}
			if (nextMouse === nextKeyboard) {
				await wallpaper.setInteractive(nextMouse, WALLPAPER);
			} else {
				await attachWith({
					windowLabel: WALLPAPER,
					monitor: monitorName(),
					...lastOptions.current,
					forwardMouseInput: nextMouse,
					forwardKeyboardInput: nextKeyboard,
				});
			}
		});
	};

	const setIcons = (visible: boolean) =>
		act("icons", async () => {
			await wallpaper.setDesktopIconsVisible(visible);
			await sleep(300);
		});

	const dump = () =>
		act("dump", async () => {
			note(await wallpaper.dumpDesktop());
		});

	const getImage = () =>
		act("wallpaper-image", async () => {
			note(
				`wallpaper-image: ${JSON.stringify({
					path: await wallpaper.getWallpaperImage(),
				})}`,
			);
		});

	const startOcclusion = async () => {
		if (await act("occlusion", () => wallpaper.startOcclusionMonitor())) {
			setOcclusion(true);
		}
	};

	const stopOcclusion = async () => {
		if (await act("occlusion", () => wallpaper.stopOcclusionMonitor())) {
			setOcclusion(false);
		}
	};

	const selected = choices.some((choice) => choice.value === placement) ? placement : "keep";

	return (
		<>
			<fieldset>
				<legend>Status</legend>
				<div id="status">{status}</div>
			</fieldset>

			<fieldset>
				<legend>Attach</legend>
				<label>
					Placement{" "}
					<select
						id="placement"
						onChange={(e) => setPlacement(e.target.value)}
						value={selected}>
						{choices.map((choice) => (
							<option
								key={choice.value}
								value={choice.value}>
								{choice.label}
							</option>
						))}
					</select>
				</label>
				<div>
					<button
						onClick={attach}
						type="button">
						Attach
					</button>
					<button
						onClick={detach}
						type="button">
						Detach
					</button>
				</div>
			</fieldset>

			<fieldset>
				<legend>Level</legend>
				<button
					onClick={() => act("pin", () => wallpaper.pin(WALLPAPER))}
					type="button">
					Pin
				</button>
				<button
					onClick={() => act("unpin", () => wallpaper.unpin(WALLPAPER))}
					type="button">
					Unpin
				</button>
			</fieldset>

			<fieldset>
				<legend>Input</legend>
				<label>
					<input
						checked={mouse}
						onChange={(e) => changeInput(e.target.checked, keyboard)}
						type="checkbox"
					/>{" "}
					mouse
				</label>{" "}
				<label>
					<input
						checked={keyboard}
						onChange={(e) => changeInput(mouse, e.target.checked)}
						type="checkbox"
					/>{" "}
					keyboard
				</label>
			</fieldset>

			<fieldset>
				<legend>Desktop</legend>
				<button
					onClick={() => setIcons(true)}
					type="button">
					Show icons
				</button>
				<button
					onClick={() => setIcons(false)}
					type="button">
					Hide icons
				</button>
				<button
					onClick={() => act("repaint", () => wallpaper.repaintDesktop())}
					type="button">
					Repaint
				</button>
				<button
					onClick={dump}
					type="button">
					Dump desktop
				</button>
			</fieldset>

			<fieldset>
				<legend>Visibility</legend>
				<table>
					<thead>
						<tr>
							<th>Monitor</th>
							<th>State</th>
							<th>Reasons</th>
							<th>Wallpapers</th>
						</tr>
					</thead>
					<tbody>
						{rows.map((row) => (
							<tr key={row.monitor}>
								<td>{row.monitor}</td>
								<td className={row.visible ? "visible" : "hidden"}>{row.visible ? "visible" : "hidden"}</td>
								<td>{row.reasons.join(", ") || "-"}</td>
								<td>{row.windowLabels.length}</td>
							</tr>
						))}
					</tbody>
				</table>
			</fieldset>

			<div
				id="log"
				ref={logRef}>
				{log}
			</div>

			<fieldset>
				<legend>Only in Tauri</legend>
				<div>
					<label>
						Wallpaper image{" "}
						<input
							onChange={(e) => setImagePath(e.target.value)}
							placeholder="C:\path\to\image.png"
							type="text"
							value={imagePath}
						/>
					</label>
					<button
						onClick={() => act("wallpaper-image", () => wallpaper.setWallpaperImage(imagePath))}
						type="button">
						Set image
					</button>
					<button
						onClick={getImage}
						type="button">
						Get image
					</button>
				</div>
				<div>
					<button
						disabled={occlusion}
						onClick={startOcclusion}
						type="button">
						Start occlusion monitor
					</button>
					<button
						disabled={!occlusion}
						onClick={stopOcclusion}
						type="button">
						Stop occlusion monitor
					</button>
				</div>
			</fieldset>
		</>
	);
};

const rootElement = document.getElementById("root");

if (!rootElement) {
	throw new Error("Failed to find the root element");
}

ReactDOM.createRoot(rootElement).render(
	<React.StrictMode>
		<App />
	</React.StrictMode>,
);
