export const SYSTEM_NAMES = [
	"Win",
	"Win32",
	"Windows 7",
	"Windows 8",
	"Windows 10",
	"Windows 11",
	"Windows build",
	"24H2",
	"macOS",
	"Mac",
	"Mac OS",
	"OS X",
	"Darwin",
	"Linux",
	"Ubuntu",
	"Debian",
	"X11",
	"Xorg",
	"Wayland",
	"XWayland",
	"GNOME",
	"KDE",
	"Plasma",
	"XFCE",
	"xfdesktop",
	"xfwm4",
	"Mutter",
	"KWin",
	"Explorer",
	"WorkerW",
	"Progman",
	"HWND",
	"NSWindow",
	"NSView",
	"Cocoa",
	"AppKit",
	"GTK",
	"Finder",
	"WebView2",
	"WebKit",
	"WebKitGTK",
	"DWM",
	"RandR",
	"Xft",
	"GDK",
	"GDI",
	"XID",
	"WKWebView",
	"taskbar",
	"dock",
	"menu bar",
];

/**
 * A lone lowercase `windows` is the plural of "window", so only the capitalised word, `windows` plus a
 * version or `build`, and a device path count.
 */
const SYSTEM_PATTERNS = [
	/(?<![\p{L}\p{N}_])Windows(?![\p{L}\p{N}_])/u,
	/(?<![\p{L}\p{N}_])windows\s+(?:\d|build|os|only)/iu,
	/\\\\\.\\|(?<![\p{L}\p{N}_])DISPLAY\d/iu,
];

const WORD = "[\\p{L}\\p{N}_]";
const SYSTEM_NAME = new RegExp(
	`(?<!${WORD})(?:${SYSTEM_NAMES.map((name) => name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&").replace(/ /g, "\\s+")).join("|")})(?!${WORD})`,
	"iu",
);

const DESCRIPTION_KEYS = new Set([
	"doc",
	"title",
	"description",
]);

function readable(key: string, text: string): string {
	if (key === "code") {
		return [
			...text.matchAll(/(?:^|\s)\/\/\s?(.*)$/gm),
		]
			.map((match) => match[1] ?? "")
			.join("\n");
	}
	return DESCRIPTION_KEYS.has(key) ? text : "";
}

export function namesSystem(text: string): boolean {
	return SYSTEM_NAME.test(text) || SYSTEM_PATTERNS.some((pattern) => pattern.test(text));
}

export function systemNamesIn(value: unknown, path = ""): string[] {
	if (Array.isArray(value)) {
		return value.flatMap((item, index) => {
			const label =
				(item as {
					name?: string;
					id?: string;
					identifier?: string;
				} | null) ?? {};
			return systemNamesIn(item, `${path}[${label.name ?? label.id ?? label.identifier ?? index}]`);
		});
	}
	if (value === null || typeof value !== "object") {
		return [];
	}
	return Object.entries(value).flatMap(([key, child]) => {
		if (typeof child !== "string") {
			return systemNamesIn(child, `${path}.${key}`);
		}
		const text = readable(key, child);
		return namesSystem(text)
			? [
					`${path}.${key}: ${text}`,
				]
			: [];
	});
}

const FENCE = /^\s*(?:```|~~~)\s*([\w+-]*)/;

const HASH_LANGUAGES = new Set([
	"sh",
	"bash",
	"shell",
	"zsh",
	"toml",
	"yaml",
	"yml",
	"python",
	"py",
]);

const COMMENTLESS_LANGUAGES = new Set([
	"json",
	"text",
	"txt",
]);

function commentsOf(
	line: string,
	language: string,
	state: {
		block: boolean;
	},
): string {
	if (COMMENTLESS_LANGUAGES.has(language)) {
		return "";
	}
	if (HASH_LANGUAGES.has(language)) {
		return /(?:^|\s)#\s?(.*)$/.exec(line)?.[1] ?? "";
	}
	const found: string[] = [];
	let rest = line;
	if (state.block) {
		const end = rest.indexOf("*/");
		if (end === -1) {
			return rest;
		}
		found.push(rest.slice(0, end));
		rest = rest.slice(end + 2);
		state.block = false;
	}
	for (;;) {
		const open = /(?:^|\s)\/\*/.exec(rest);
		if (open === null) {
			break;
		}
		const body = rest.slice(open.index + open[0].length);
		const end = body.indexOf("*/");
		if (end === -1) {
			found.push(body);
			state.block = true;
			rest = rest.slice(0, open.index);
			break;
		}
		found.push(body.slice(0, end));
		rest = rest.slice(0, open.index) + body.slice(end + 2);
	}
	const comment = /(?:^|\s)\/\/\s?(.*)$/.exec(rest);
	if (comment !== null) {
		found.push(comment[1] ?? "");
	}
	return found.join(" ");
}

export function readableMarkdown(lines: readonly string[]): string[] {
	let language: string | null = null;
	const state = {
		block: false,
	};
	return lines.map((line) => {
		const fence = FENCE.exec(line);
		if (fence !== null) {
			language = language === null ? (fence[1] ?? "").toLowerCase() : null;
			state.block = false;
			return "";
		}
		return language === null ? line : commentsOf(line, language, state);
	});
}

function namingLines(readable: readonly string[], numbers: readonly number[]): string[] {
	const out: string[] = [];
	readable.forEach((text, index) => {
		const next = readable[index + 1] ?? "";
		const wraps =
			text !== "" && next !== "" && !namesSystem(text) && !namesSystem(next) && namesSystem(`${text} ${next}`);
		if (namesSystem(text) || wraps) {
			out.push(`${numbers[index]}: ${text.trim()}`);
		}
	});
	return out;
}

export function systemNamesInMarkdown(markdown: string): string[] {
	const lines = markdown.split(/\r?\n/);
	return namingLines(
		readableMarkdown(lines),
		lines.map((_, index) => index + 1),
	);
}

export function systemNamesInRustDocs(source: string): string[] {
	const out: string[] = [];
	let block: string[] = [];
	let numbers: number[] = [];
	const flush = () => {
		out.push(...namingLines(readableMarkdown(block), numbers));
		block = [];
		numbers = [];
	};
	source.split(/\r?\n/).forEach((line, index) => {
		const doc = /^\s*\/\/[/!]($|[^/].*$)/.exec(line);
		if (doc === null) {
			flush();
			return;
		}
		block.push((doc[1] ?? "").replace(/^ /, ""));
		numbers.push(index + 1);
	});
	flush();
	return out;
}

/** `line: text` for every `name`, `description` and `label` value of an issue form that names a system. */
export function systemNamesInForm(source: string): string[] {
	const out: string[] = [];
	source.split(/\r?\n/).forEach((line, index) => {
		const value = /^\s*(?:- )?(?:name|description|label):\s*(.*)$/.exec(line)?.[1]?.trim();
		if (value !== undefined && namesSystem(value)) {
			out.push(`${index + 1}: ${value}`);
		}
	});
	return out;
}

/** `markdown` with every line that is exactly `line` emptied, so the line numbers of the rest stay. */
export function withoutLine(markdown: string, line: string): string {
	return markdown
		.split(/\r?\n/)
		.map((text) => (text === line ? "" : text))
		.join("\n");
}
