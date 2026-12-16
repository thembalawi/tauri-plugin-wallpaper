import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { $ } from "bun";
import { ALLOWED, commentsOf, metaComments, SCANNED } from "./comment-scan";

const root = join(import.meta.dir, "..");

describe("comments", () => {
	test("no comment in a tracked source or workflow file names the owner, a ruling, a review or a work unit", async () => {
		const files = (await $`git ls-files`.cwd(root).text()).split("\n").filter((file) => SCANNED.test(file));
		expect(files).toContain("lib/main.ts");
		expect(files).toContain("src/lib.rs");
		expect(files).toContain(".github/workflows/release.yml");
		const hits = files.flatMap((file) => metaComments(file, readFileSync(join(root, file), "utf8")));
		expect(hits).toEqual([]);
	});

	test("the allow-list names only comments that exist", () => {
		for (const key of Object.keys(ALLOWED)) {
			const [file, line] = [
				key.slice(0, key.lastIndexOf(":")),
				Number(key.slice(key.lastIndexOf(":") + 1)),
			];
			const found = commentsOf(file, readFileSync(join(root, file), "utf8")).some((comment) => comment.line === line);
			expect(found).toBe(true);
		}
	});

	test("the scanner finds a meta word in each comment style and nowhere else", () => {
		const script = [
			'const url = "https://owner.example"; // the owner decided',
			'const text = "the owner"; const regex = /\\/\\/ owner/;',
			"/* a ruling */",
			"/** Review of U1. */",
			"function f() {} // fine",
		].join("\n");
		expect(metaComments("a.ts", script)).toEqual([
			"a.ts:1: the owner decided",
			"a.ts:3: a ruling",
			"a.ts:4: Review of U1.",
		]);
		const rust = [
			'let a = "// owner"; // see CLAUDE.md',
			'let b = r#"// a ruling"#; let c = \'"\'; /// stage 2 only',
			"//! Claude wrote this",
			"let lifetime: &'a str = x; // owner of the data",
			"/* a /* nested */ finding */",
			"let ok = 1; // SAFETY: the pointer is valid",
		].join("\n");
		expect(metaComments("a.rs", rust)).toEqual([
			"a.rs:1: see CLAUDE.md",
			"a.rs:2: stage 2 only",
			"a.rs:3: Claude wrote this",
			"a.rs:4: owner of the data",
			"a.rs:5: a /* nested */ finding",
		]);
		const workflow = [
			"# the owner's click",
			"name: Release # U4",
			'run: echo "# owner" # reviewed by hand',
			"url: https://example.com/#owner",
			"#!/bin/sh",
		].join("\n");
		expect(metaComments("a.yml", workflow)).toEqual([
			"a.yml:1: the owner's click",
			"a.yml:2: U4",
			"a.yml:3: reviewed by hand",
		]);
		expect(metaComments("a.css", "/* CLAUDE.md */\na { content: 'owner'; }")).toEqual([
			"a.css:1: CLAUDE.md",
		]);
		expect(metaComments("a.html", "<!-- stage 3 -->\n<script>// S5 here\nlet owner;</script>")).toEqual([
			"a.html:1: stage 3",
			"a.html:2: S5 here",
		]);
	});

	test("the scanner finds a comment that says how the code was tested, also across two lines", () => {
		const rust = [
			"//! Not tried on a Mac: a claim",
			"//! Built without a",
			"//! Mac, as a fact",
			"// Unverified claim",
			"// no Mac here",
			"// it was never run on a device",
			"let a = 1; // without a real device",
			"// it is verified, an unverifiedness, a mac here, run on a Mac",
		].join("\n");
		expect(metaComments("a.rs", rust)).toEqual([
			"a.rs:1: Not tried on a Mac: a claim",
			"a.rs:2: Built without a",
			"a.rs:4: Unverified claim",
			"a.rs:5: no Mac here",
			"a.rs:6: it was never run on a device",
			"a.rs:7: without a real device",
		]);
		expect(metaComments("a.ts", "// not tried on a runner\nconst a = 1; // unverified\n")).toEqual([
			"a.ts:1: not tried on a runner",
			"a.ts:2: unverified",
		]);
		expect(metaComments("a.ts", "// without a doubt, a device or a Mac\n")).toEqual([]);
	});

	test("the scanner finds a comment that names the test setup, also in a Rust ignore reason", () => {
		const rust = [
			"// runs under Xvfb on :9",
			"// xvfb-run starts it",
			"/// WSL networking hangs here",
			"// under WSLg the socket moves",
			"// never Xephyr windows",
			"// an invisible display",
			"// cross-compiled for the other targets",
			"// from /mnt/d/repo",
			"// the net is not exercised there",
			"// which the lab measured",
			"// run in our lab",
			"// as lab measured",
			'#[ignore = "creates a window: run in the lab"]',
			'#[ignore = "creates a window: set A_LAB=1 under an X display"]',
		].join("\n");
		expect(metaComments("a.rs", rust)).toEqual([
			"a.rs:1: runs under Xvfb on :9",
			"a.rs:2: xvfb-run starts it",
			"a.rs:3: WSL networking hangs here",
			"a.rs:4: under WSLg the socket moves",
			"a.rs:5: never Xephyr windows",
			"a.rs:6: an invisible display",
			"a.rs:7: cross-compiled for the other targets",
			"a.rs:8: from /mnt/d/repo",
			"a.rs:9: the net is not exercised there",
			"a.rs:10: which the lab measured",
			"a.rs:11: run in our lab",
			"a.rs:12: as lab measured",
			"a.rs:13: creates a window: run in the lab",
		]);
		expect(metaComments("a.ts", "// the lab's display\nconst a = 1; /* not exercised */\n")).toEqual([
			"a.ts:1: the lab's display",
			"a.ts:2: not exercised",
		]);
		expect(metaComments("a.yml", "# Xvfb only\nrun: xvfb-run bun test # in the lab\n")).toEqual([
			"a.yml:1: Xvfb only",
			"a.yml:2: in the lab",
		]);
	});

	test("an identifier that holds a setup word is not one", () => {
		const rust = [
			"// see tools/lab/run.sh and `mod lab`",
			"// gtk::lab runs with LAB_DESKTOP=none and TAURI_PLUGIN_WALLPAPER_LAB=1; gtk::lab measured it",
			"// the `lab` module, the label, the labels, a collab, the labs",
			"// is_wsl, wslpath_like, a visible window, the mountain at /mnt",
			'#[ignore = "toggles the desktop icons"]',
			'let s = "the lab under Xvfb"; // fine',
			"fn lab() {} // fine",
		].join("\n");
		expect(metaComments("a.rs", rust)).toEqual([]);
		expect(metaComments("a.ts", 'const lab = "WSL Xvfb"; // a lab_window and LAB_WM\n')).toEqual([]);
	});

	test("a word that only contains a meta word is not one", () => {
		const source = "// the previewer finds a stage, a source U and S5x, an unowned file\n";
		expect(metaComments("a.ts", source)).toEqual([]);
	});
});
