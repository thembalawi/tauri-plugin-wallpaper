import { describe, expect, test } from "bun:test";
import { readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { SUPPORT } from "../scripts/support";
import {
	readableMarkdown,
	systemNamesInForm,
	systemNamesInMarkdown,
	systemNamesInRustDocs,
	withoutLine,
} from "./system-names";
import { testSetupWords } from "./test-setup-words";

const root = join(import.meta.dir, "..");

const PAGES = [
	"README.md",
	"CHANGELOG.md",
	"TUTORIAL.md",
	"SECURITY.md",
	"examples/README.md",
];

function rustFiles(dir: string): string[] {
	return readdirSync(join(root, dir), {
		withFileTypes: true,
	}).flatMap((entry) => {
		const path = `${dir}/${entry.name}`;
		if (entry.isDirectory()) {
			return rustFiles(path);
		}
		return entry.name.endsWith(".rs")
			? [
					path,
				]
			: [];
	});
}

/**
 * `src/platform/` is a private module, so rustdoc never shows its docs; they name the engines each adapter
 * drives.
 */
const INTERNAL = "src/platform/";

describe("docs", () => {
	test("README.md holds the support sentence word for word, on a line of its own, once", () => {
		const lines = readFileSync(join(root, "README.md"), "utf8").split(/\r?\n/);
		expect(lines.filter((line) => line === SUPPORT)).toEqual([
			SUPPORT,
		]);
		expect(SUPPORT).toBe(
			"tauri-plugin-wallpaper runs on Windows 10 (22H2) and Windows 11, on Linux desktops with X11 or XWayland, and on macOS.",
		);
	});

	for (const page of PAGES) {
		test(`${page} names no system, desktop shell or version of one outside the support sentence`, () => {
			expect(systemNamesInMarkdown(withoutLine(readFileSync(join(root, page), "utf8"), SUPPORT))).toEqual([]);
		});
	}

	test("only the exact support sentence is left out of the check", () => {
		expect(systemNamesInMarkdown(withoutLine(`${SUPPORT}\n`, SUPPORT))).toEqual([]);
		expect(systemNamesInMarkdown(withoutLine(`${SUPPORT} Also on Linux.\n`, SUPPORT))).toEqual([
			`1: ${SUPPORT} Also on Linux.`,
		]);
	});

	test("the Rust doc comments under src/ name no system, desktop shell or version of one", () => {
		const files = rustFiles("src").filter((file) => !file.startsWith(INTERNAL));
		expect(files).toContain("src/desktop.rs");
		expect(files).toContain("src/models.rs");
		const hits = files.flatMap((file) =>
			systemNamesInRustDocs(readFileSync(join(root, file), "utf8")).map((hit) => `${file}:${hit}`),
		);
		expect(hits).toEqual([]);
	});

	test("the module left out of that check is private, so rustdoc never shows its docs", () => {
		const lib = readFileSync(join(root, "src", "lib.rs"), "utf8");
		expect(lib).toMatch(/^mod platform;$/m);
		expect(lib).not.toMatch(/pub\s+(?:\(crate\)\s+)?mod\s+platform|pub use platform/);
	});

	const forms = join(root, ".github", "ISSUE_TEMPLATE");
	for (const form of readdirSync(forms).filter((file) => file.endsWith(".yml"))) {
		test(`issue form ${form} names no system in its prose fields`, () => {
			expect(systemNamesInForm(readFileSync(join(forms, form), "utf8"))).toEqual([]);
		});
	}

	test("the form check reads name, description and label values, not placeholders or code", () => {
		const form = [
			"name: Bug report",
			"body:",
			"  - type: input",
			"    attributes:",
			"      label: Windows build",
			"      description: Run winver on Linux.",
			'      placeholder: "24H2, build 26100"',
			"  - type: textarea",
			"    attributes:",
			"      label: Repro",
			"      placeholder: |",
			"        const win = new BrowserWindow({ skipTaskbar: true });",
		].join("\n");
		expect(systemNamesInForm(form)).toEqual([
			"5: Windows build",
			"6: Run winver on Linux.",
		]);
	});

	test("the check reads prose and the comments in code blocks, not code", () => {
		const markdown = [
			"Runs on Windows.",
			"",
			"```ts",
			'const monitor = "\\\\.\\\\DISPLAY1"; // not read: a string',
			"await attach(win); // runs on macOS",
			"/* a block comment about Wayland */",
			"/* opens",
			"   on X11 */",
			"const win = skipTaskbar;",
			"```",
			"",
			"```bash",
			"# on Linux",
			"bun run build",
			"```",
			"",
			"```json",
			'{ "note": "Linux" }',
			"```",
			"",
			"Back in prose: `HWND` and the menu",
			"bar. See the dock.",
		].join("\n");
		expect(systemNamesInMarkdown(markdown)).toEqual([
			"1: Runs on Windows.",
			"5: runs on macOS",
			"6: a block comment about Wayland",
			"8: on X11",
			"13: on Linux",
			"21: Back in prose: `HWND` and the menu",
			"22: bar. See the dock.",
		]);
		expect(
			readableMarkdown([
				"```ts",
				"const a = 1; // note",
				"```",
				"plain",
			]),
		).toEqual([
			"",
			"note",
			"",
			"plain",
		]);
		expect(
			systemNamesInMarkdown(
				"The attached windows and the `windows` list.\n\n```ts\nconst windows = 1; // the windows\n```",
			),
		).toEqual([]);
	});

	test("the check reads Rust doc comments, and a code block in one by its comments", () => {
		const source = [
			"//! Module docs for Windows.",
			"",
			"/// Fine.",
			"/// ```ignore",
			"/// let x = Linux; // on macOS",
			"/// ```",
			"fn a() {}",
			"// A plain comment about Wayland is not a doc comment.",
			"//// Neither is this: Linux.",
			"/// The monitor name, as the system reports it.",
			"/// On GNOME.",
			"fn b() {}",
		].join("\n");
		expect(systemNamesInRustDocs(source)).toEqual([
			"1: Module docs for Windows.",
			"5: on macOS",
			"11: On GNOME.",
		]);
	});
});

const PUBLIC_FILES = [
	"README.md",
	"CHANGELOG.md",
	"CONTRIBUTING.md",
	"SECURITY.md",
	"TUTORIAL.md",
	"examples/README.md",
	...readdirSync(join(root, ".github", "ISSUE_TEMPLATE")).map((form) => `.github/ISSUE_TEMPLATE/${form}`),
	...readdirSync(join(root, "skills"), {
		recursive: true,
		withFileTypes: true,
	})
		.filter((entry) => entry.isFile())
		.map((entry) => relative(root, join(entry.parentPath, entry.name)).replaceAll("\\", "/")),
];

describe("public files", () => {
	for (const file of PUBLIC_FILES) {
		test(`${file} says nothing about how the code is tested`, () => {
			expect(testSetupWords(readFileSync(join(root, file), "utf8"))).toEqual([]);
		});
	}

	test("the scan covers the issue forms", () => {
		expect(PUBLIC_FILES).toContain(".github/ISSUE_TEMPLATE/bug_report.yml");
	});

	test("the scanner finds each test setup word, also across a line break", () => {
		const fixture = [
			"Runs under xvfb-run and Xvfb.",
			"A headless browser in the lab, through WSL.",
			"An invisible window on a virtual",
			"display, a Virtual Screen and a virtual desktop.",
			"Built without a Mac, without a real device, without a desktop.",
			"Cross-compiled; we cross-compile at /mnt/d/repo, blind.",
			"Checked on Xephyr.",
			"The path was not exercised.",
			"The path was not tried.",
			"The path is unverified.",
			"Checked on WSLg.",
		].join("\n");
		expect(testSetupWords(fixture)).toEqual([
			"1: xvfb",
			"1: Xvfb",
			"2: headless",
			"2: lab",
			"2: WSL",
			"3: invisible",
			"3: virtual display",
			"4: Virtual Screen",
			"4: virtual desktop",
			"5: without a Mac",
			"5: without a real device",
			"5: without a desktop",
			"6: Cross-compil",
			"6: cross-compil",
			"6: /mnt/",
			"6: blind",
			"7: Xephyr",
			"8: not exercised",
			"9: not tried",
			"10: unverified",
			"11: WSL",
		]);
	});

	test("a word that only contains a test setup word is not one", () => {
		const text = [
			"A label, labs, a collab, wsl, the Blinds, a visible window,",
			"virtual-screen bounds, a virtual machine, without a doubt,",
			"a mountain at /mnt and a nonxvfb name.",
		].join("\n");
		expect(testSetupWords(text)).toEqual([]);
	});
});
