import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { type FieldReference, type Reference, referenceOf, type Sample, type TypeReference } from "./reference";
import { SUPPORT } from "./support";

const ROOT = join(import.meta.dir, "..");
const DEFAULT_PERMISSION = "wallpaper:default";

export function skillDir(name: string): string {
	return `skills/${name}`;
}

function linked(text: string): string {
	return text.replace(/\{@link\s+([^}\s]+)\s*\}/g, "`$1`");
}

function flat(text: string): string {
	return linked(text)
		.replace(/\s*\n\s*/g, " ")
		.trim();
}

function cell(text: string): string {
	return flat(text).replaceAll("|", "\\|");
}

export function slug(heading: string): string {
	return heading
		.toLowerCase()
		.replace(/[^\p{L}\p{N} _-]/gu, "")
		.replaceAll(" ", "-");
}

export function firstSentence(text: string): string {
	const paragraph = flat(text.split(/\n\s*\n/)[0] ?? "");
	return /^(.*?[.!?])(?=\s|$)/.exec(paragraph)?.[1] ?? paragraph;
}

function sample(reference: Reference, id: string): Sample {
	const found = reference.samples.find((s) => s.id === id);
	if (found === undefined) {
		throw new Error(`examples/docs has no sample ${id}`);
	}
	return found;
}

function fence(language: string, code: string): string {
	return `\`\`\`${language}\n${code.trimEnd()}\n\`\`\``;
}

function fieldTable(fields: readonly FieldReference[]): string {
	const rows = fields.map(
		(field) => `| \`${field.name}${field.optional ? "?" : ""}\` | \`${cell(field.type)}\` | ${cell(field.doc)} |`,
	);
	return [
		"| Field | Type | Description |",
		"| --- | --- | --- |",
		...rows,
	].join("\n");
}

function typeSection(type: TypeReference): string {
	const body =
		type.kind === "type" ? fence("ts", `type ${type.name} = ${type.definition ?? ""};`) : fieldTable(type.fields);
	return `### \`${type.name}\`\n\n${linked(type.doc)}\n\n${body}`;
}

function frontmatter(reference: Reference): string {
	const description = [
		`Writes correct Tauri 2 code with ${reference.name}, the plugin that puts a window behind the desktop icons as a live wallpaper.`,
		"Use when a Tauri app should become a desktop wallpaper or live wallpaper, sit behind the icons on a chosen monitor,",
		"take mouse and keyboard input on the desktop, pause while hidden, pin a window above Show Desktop, hide the desktop icons,",
		"set the desktop wallpaper image, or recover when the desktop restarts.",
	].join(" ");
	return [
		"---",
		`name: ${reference.name}`,
		`description: ${description}`,
		"license: MIT",
		"---",
	].join("\n");
}

const REQUIREMENT_NAMES: Record<string, string> = {
	rust: "Rust",
	tauri: "Tauri",
};

function requirementText(reference: Reference): string {
	return reference.requirements
		.map(
			(requirement) =>
				`${REQUIREMENT_NAMES[requirement.name] ?? `\`${requirement.name}\``} ${requirement.minimum.replace(/^(\d+\.\d+)\.0$/, "$1")}`,
		)
		.join(", ")
		.replace(/, ([^,]*)$/, " and $1");
}

function pluginLine(reference: Reference): string {
	const line = /^\s*(\.plugin\(.*\))\s*$/m.exec(sample(reference, "rust-setup").code)?.[1];
	if (line === undefined) {
		throw new Error("examples/docs/rust-setup.rs registers no plugin");
	}
	return line;
}

function skillMarkdown(reference: Reference): string {
	const first = sample(reference, "first-wallpaper");
	const capability = sample(reference, "wallpaper-capability");
	const listeners = new Set(reference.events.map((event) => event.listener));
	const functions = reference.functions
		.filter((fn) => !listeners.has(fn.name))
		.map(
			(fn) =>
				`| \`${fn.name}(${fn.params.map((p) => `${p.name}${p.optional ? "?" : ""}`).join(", ")})\` | ${cell(firstSentence(fn.doc))} |`,
		)
		.join("\n");
	const events = reference.events
		.map(
			(event) =>
				`| \`${event.name}\` | \`${event.listener}\` | ${event.fields.map((f) => `\`${f.name}\``).join(", ")} | ${cell(firstSentence(event.doc))} |`,
		)
		.join("\n");
	const recipes = reference.samples
		.map((s) => `\`${s.id}\` (${s.title.replace(/\.$/, "").replace(/^./, (c) => c.toLowerCase())})`)
		.join(", ");
	return `${frontmatter(reference)}

# ${reference.name}

A Tauri 2 plugin that puts a window behind the desktop icons as the desktop wallpaper, with mouse and keyboard input, visibility events and recovery; it also pins windows above Show Desktop and sets the desktop wallpaper image. This skill describes version ${reference.version}; it needs ${requirementText(reference)} or newer.

${SUPPORT}

## Install

${fence("bash", `cargo add ${reference.name}\nbun add ${reference.name}`)}

Run \`cargo add\` in the app's \`src-tauri\` folder. Keep \`@tauri-apps/api\` on the minor version of the app's Tauri crate: the Tauri CLI stops a build when the two differ.

## Minimal setup

All three parts are needed.

1. Register the plugin on the app's \`tauri::Builder\`:

${fence("rust", `tauri::Builder::default()\n    ${pluginLine(reference)}`)}

2. Grant \`${DEFAULT_PERMISSION}\` in a capability file in \`src-tauri/capabilities/\`; \`windows\` lists the window labels that call the plugin.

${fence(capability.language, capability.code)}

3. ${first.title}

${fence(first.language, first.code)}

## Rules

1. **Plugin, permission, package.** Every frontend call rejects unless the Rust builder registers \`tauri_plugin_wallpaper::init()\` and a capability grants \`${DEFAULT_PERMISSION}\` (or the single permissions in references/api.md) to the calling window. Install both the crate and the npm package.
2. **Labels, not window objects.** Every window function takes a window label string; with no argument it acts on the calling window. \`attach\` also takes options: \`attach({ windowLabel, monitor, forwardMouseInput, forwardKeyboardInput })\`. Every function returns a Promise: \`await\` it.
3. **Feature-detect first.** \`await capabilities()\` before showing wallpaper features: when \`attach\` is false, hide them instead of letting calls reject. Check \`pin\`, \`interactive\`, \`occlusion\` and \`wallpaperImage\` before those features; \`icons\`, \`iconsCovered\` and \`keyboardInput\` are absent when \`attach\` is false. An \`attach\` error that names an environment variable means the app must be started with that variable.
4. **The wallpaper window.** Configure it with \`visible: false\`, \`decorations: false\` and \`skipTaskbar: true\`, attach it, then \`show()\` it: a window left hidden stays hidden behind the icons. An attach that has to wait for the desktop returns at once; \`onAttached\` or \`onAttachFailed\` follows.
5. **Monitors.** Without \`monitor\` the window keeps its current rect. \`monitor\` takes a \`name\` from \`availableMonitors()\` (\`@tauri-apps/api/window\`), or a monitor name from a \`wallpaper://visibility\` or \`wallpaper://geometry\` event; an unknown name rejects. One window covers one monitor: for every display, create one window per monitor and attach each (the \`one-per-monitor\` recipe).
6. **Lost windows.** Every app listens with \`onLost\`: the desktop destroyed the window, and the plugin never recreates it. Wait until \`WebviewWindow.getByLabel(windowLabel)\` returns \`null\`, create the window again and \`attach\` it (the \`recreate-after-lost\` recipe). Creating windows from the frontend needs \`core:webview:allow-create-webview-window\` in the capability; a Rust command that creates the window must be \`async\`, because a synchronous one can deadlock. \`onReattached\` needs no action.
7. **Wallpaper image.** \`detach\` every attached window before \`setWallpaperImage\`: changing the image can rebuild the desktop layer, which destroys attached windows and ends in \`wallpaper://lost\` (the \`wallpaper-image\` recipe).
8. **Pause while hidden.** \`onVisibilityChanged\` and \`visibility()\` work at once; \`onOcclusionChanged\` fires only after \`startOcclusionMonitor()\`. Pause on \`visible: false\` or \`occluded: true\` (the \`pause-when-hidden\` recipe). Only \`fullscreen\`, \`covered\`, \`locked\` and \`displayOff\` hide the wallpaper; \`onBattery\`, \`batterySaver\` and \`remoteSession\` are reported while it stays visible.
9. **Input.** No input reaches a wallpaper unless \`forwardMouseInput\` or \`forwardKeyboardInput\` is passed to \`attach\`. \`setInteractive(true)\` and \`setInteractive(false)\` turn both on or off; to change only one, attach again with the new flags. The page gets ordinary DOM events; keys arrive only after a click on the wallpaper. Call \`preventDefault()\` on \`contextmenu\` in the wallpaper page, or the web view may open its own menu on the desktop.
10. **Listeners and teardown.** Each \`on*\` helper returns a Promise of an unlisten function: \`await\` it and call that function when the listener is no longer needed. Closing an attached window needs no \`detach\`; \`wallpaper://detached\` fires for it. \`setDesktopIconsVisible\` changes the user's desktop: keep what \`desktopIconsVisible()\` returned and restore it on close.

\`pin\` and \`unpin\` are for normal windows (on top, kept through Show Desktop), not wallpapers. From Rust, the same calls are on \`app.wallpaper()\` through \`WallpaperExt\` (the \`rust-setup\` recipe); the Rust API is documented on docs.rs.

## Functions

Everything is exported from \`${reference.name}\`.

| Function | What it does |
| --- | --- |
${functions}

## Events

Each listener returns \`Promise<UnlistenFn>\`; the names are also on \`WallpaperEvent\`.

| Event | Listener | Payload | When |
| --- | --- | --- | --- |
${events}

## References

- [references/api.md](references/api.md): read for exact signatures, the option and payload types, \`Capabilities\`, and every permission identifier when a capability lists permissions one by one.
- [references/events.md](references/events.md): read before writing a listener, for each event's payload fields.
- [references/recipes.md](references/recipes.md): read for a complete, compiled sample: ${recipes}.
`;
}

function permissionsMarkdown(reference: Reference): string {
	const set = reference.permissions.find((permission) => permission.identifier === DEFAULT_PERMISSION);
	const commands = new Map<
		string,
		{
			allow: string;
			deny: string;
		}
	>();
	for (const permission of reference.permissions) {
		for (const [command, kind] of [
			...permission.allow.map((c) => [
				c,
				"allow",
			]),
			...permission.deny.map((c) => [
				c,
				"deny",
			]),
		] as [
			string,
			"allow" | "deny",
		][]) {
			const row = commands.get(command) ?? {
				allow: "",
				deny: "",
			};
			row[kind] = permission.identifier;
			commands.set(command, row);
		}
	}
	const rows = [
		...commands,
	]
		.map(([command, row]) => `| \`${command}\` | \`${row.allow}\` | \`${row.deny}\` |`)
		.join("\n");
	return `\`${DEFAULT_PERMISSION}\`: ${set?.description ?? ""}. It holds ${(set?.permissions ?? []).map((p) => `\`${p}\``).join(", ")}.

| Command | Allow | Deny |
| --- | --- | --- |
${rows}`;
}

function apiMarkdown(reference: Reference): string {
	const functions = reference.functions
		.map((fn) => {
			const params = fn.params
				.filter((param) => param.doc !== "")
				.map((param) => `- \`${param.name}\`: ${flat(param.doc)}`);
			return [
				`### \`${fn.name}\``,
				fence("ts", fn.signature),
				linked(fn.doc),
				...(params.length > 0
					? [
							params.join("\n"),
						]
					: []),
			].join("\n\n");
		})
		.join("\n\n");
	const constants = reference.constants
		.map(
			(constant) =>
				`### \`${constant.name}\`\n\n${fence("ts", `const ${constant.name}: ${constant.type}`)}\n\n${linked(constant.doc)}`,
		)
		.join("\n\n");
	const contents = [
		"## Contents",
		"",
		`- [Functions](#functions): ${reference.functions.map((fn) => `\`${fn.name}\``).join(", ")}`,
		`- [Constants](#constants): ${reference.constants.map((constant) => `\`${constant.name}\``).join(", ")}`,
		`- [Types](#types): ${reference.types.map((type) => `\`${type.name}\``).join(", ")}`,
		"- [Permissions](#permissions)",
	].join("\n");
	return `# ${reference.name} ${reference.version} API

Everything is exported from \`${reference.name}\` and runs in the app's web view. Event payloads are in [events.md](events.md).

${contents}

## Functions

${functions}

## Constants

${constants}

## Types

${reference.types.map(typeSection).join("\n\n")}

## Permissions

${permissionsMarkdown(reference)}
`;
}

function eventsMarkdown(reference: Reference): string {
	const events = reference.events
		.map(
			(event) =>
				`## \`${event.name}\`\n\n${linked(event.doc)}\n\nListener: \`${event.listener}\`. Constant: \`WallpaperEvent.${event.constant}\`. Payload: \`${flat(event.payload)}\`.\n\n${fieldTable(event.fields)}`,
		)
		.join("\n\n");
	return `# ${reference.name} ${reference.version} events

Each listener takes a handler for the payload and returns \`Promise<UnlistenFn>\`; \`await\` it and call the function to stop listening.

Contents: ${reference.events.map((event) => `[\`${event.name}\`](#${slug(event.name)})`).join(", ")}.

${events}
`;
}

function recipesMarkdown(reference: Reference): string {
	const recipes = reference.samples.map((s) => `## ${s.id}\n\n${s.title}\n\n${fence(s.language, s.code)}`).join("\n\n");
	return `# ${reference.name} ${reference.version} recipes

Complete samples, each compiled against the plugin: TypeScript runs in the web view, Rust in the app, JSON is a capability file.

Contents: ${reference.samples.map((s) => `[${s.id}](#${slug(s.id)})`).join(", ")}.

${recipes}
`;
}

export function skillOf(reference: Reference): Map<string, string> {
	return new Map([
		[
			"SKILL.md",
			skillMarkdown(reference),
		],
		[
			"references/api.md",
			apiMarkdown(reference),
		],
		[
			"references/events.md",
			eventsMarkdown(reference),
		],
		[
			"references/recipes.md",
			recipesMarkdown(reference),
		],
	]);
}

if (import.meta.main) {
	const reference = referenceOf();
	const dir = join(ROOT, skillDir(reference.name));
	rmSync(dir, {
		recursive: true,
		force: true,
	});
	for (const [file, text] of skillOf(reference)) {
		const path = join(dir, file);
		mkdirSync(dirname(path), {
			recursive: true,
		});
		writeFileSync(path, text);
	}
	console.log(`wrote ${skillDir(reference.name)}/`);
}
