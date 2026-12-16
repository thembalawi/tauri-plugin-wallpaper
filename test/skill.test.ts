import { describe, expect, test } from "bun:test";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { referenceOf } from "../scripts/reference";
import { skillDir, skillOf, slug } from "../scripts/skill";
import { SUPPORT } from "../scripts/support";
import { systemNamesInMarkdown, withoutLine } from "./system-names";

const root = join(import.meta.dir, "..");
const reference = referenceOf();
const dir = join(root, skillDir(reference.name));

const FIELDS = new Set([
	"name",
	"description",
	"license",
	"compatibility",
	"metadata",
	"allowed-tools",
]);

const KEYWORDS = new Set([
	"true",
	"false",
	"null",
	"try",
	"catch",
]);

const FOREIGN = new Set([
	"cargo add",
	"src-tauri",
	"preventDefault",
	"contextmenu",
	"on*",
]);

function filesOf(path: string): string[] {
	return readdirSync(path, {
		recursive: true,
		withFileTypes: true,
	})
		.filter((entry) => entry.isFile())
		.map((entry) => relative(dir, join(entry.parentPath, entry.name)).replaceAll("\\", "/"))
		.sort();
}

function split(markdown: string): {
	data: Record<string, unknown>;
	body: string;
} {
	const match = /^---\n([\s\S]*?)\n---\n([\s\S]*)$/.exec(markdown);
	if (match === null) {
		throw new Error("SKILL.md does not start with a YAML frontmatter block");
	}
	return {
		data: Bun.YAML.parse(match[1] ?? "") as Record<string, unknown>,
		body: match[2] ?? "",
	};
}

function inlineCode(markdown: string): string[] {
	const spans: string[] = [];
	let fenced = false;
	for (const line of markdown.split("\n")) {
		if (/^\s*```/.test(line)) {
			fenced = !fenced;
		} else if (!fenced) {
			for (const match of line.matchAll(/`([^`]+)`/g)) {
				spans.push(match[1] ?? "");
			}
		}
	}
	return spans;
}

function vocabulary(): {
	words: Set<string>;
	strings: Set<string>;
} {
	const words = new Set<string>();
	const strings = new Set<string>([
		reference.name,
		...reference.samples.map((sample) => sample.id),
		...reference.events.map((event) => event.name),
		...reference.permissions.map((permission) => permission.identifier),
	]);
	const addWords = (text: string) => {
		for (const match of text.matchAll(/[A-Za-z_$][\w$]*/g)) {
			words.add(match[0]);
		}
	};
	const addStrings = (text: string) => {
		for (const match of text.matchAll(/"([^"]+)"/g)) {
			strings.add(match[1] ?? "");
		}
	};
	for (const fn of reference.functions) {
		words.add(fn.name);
		addWords(fn.signature);
	}
	for (const constant of reference.constants) {
		words.add(constant.name);
		addWords(constant.type);
	}
	const fields = [
		...reference.types.flatMap((type) => type.fields),
		...reference.events.flatMap((event) => event.fields),
	];
	for (const type of reference.types) {
		words.add(type.name);
		addWords(type.definition ?? "");
		addStrings(type.definition ?? "");
		for (const value of type.values ?? []) {
			words.add(value);
		}
	}
	for (const field of fields) {
		words.add(field.name);
		addWords(field.type);
		addStrings(field.type);
	}
	for (const sample of reference.samples) {
		addWords(sample.code);
		addStrings(sample.code);
	}
	for (const permission of reference.permissions) {
		for (const command of [
			...permission.allow,
			...permission.deny,
		]) {
			words.add(command);
		}
	}
	const addDocSpans = (value: unknown, key = ""): void => {
		if (typeof value === "string" && (key === "doc" || key === "description")) {
			for (const match of value.matchAll(/`([^`]+)`/g)) {
				strings.add(match[1] ?? "");
			}
		} else if (typeof value === "object" && value !== null) {
			for (const [child, inner] of Object.entries(value)) {
				addDocSpans(inner, child);
			}
		}
	};
	addDocSpans(reference);
	return {
		words,
		strings,
	};
}

function unknownNames(markdown: string): string[] {
	const { words, strings } = vocabulary();
	const unknown: string[] = [];
	for (const span of inlineCode(markdown)) {
		if (strings.has(span) || FOREIGN.has(span)) {
			continue;
		}
		if (/^[a-z]+:\/\//.test(span) || /^[a-z-]+(?::[a-z-]+)+$/.test(span)) {
			unknown.push(span);
			continue;
		}
		if (span.includes("/")) {
			continue;
		}
		if (/^\.?[a-z0-9]+(?:-[a-z0-9]+)+$/.test(span) || /^\.[a-z]+$/.test(span)) {
			if (!FOREIGN.has(span.replace(/^\./, ""))) {
				unknown.push(span);
			}
			continue;
		}
		for (const match of span.matchAll(/"([^"]*)"/g)) {
			const text = match[1] ?? "";
			if (!strings.has(text) && !FOREIGN.has(text)) {
				unknown.push(`${span}: "${text}"`);
			}
		}
		for (const match of span.replace(/"[^"]*"/g, "").matchAll(/[A-Za-z_$][\w$]*/g)) {
			const word = match[0];
			if (!words.has(word) && !KEYWORDS.has(word) && !FOREIGN.has(word)) {
				unknown.push(`${span}: ${word}`);
			}
		}
	}
	return unknown;
}

describe("skill", () => {
	const generated = skillOf(reference);

	test("the committed skill is what scripts/skill.ts generates from the current reference", () => {
		expect(existsSync(dir)).toBe(true);
		const committed = filesOf(dir);
		const stale = [
			...new Set([
				...committed,
				...generated.keys(),
			]),
		]
			.sort()
			.filter((file) => {
				const path = join(dir, file);
				return !existsSync(path) || readFileSync(path, "utf8") !== generated.get(file);
			})
			.map((file) => `${skillDir(reference.name)}/${file} is out of date: run bun run skill`);
		expect(stale).toEqual([]);
	});

	test("SKILL.md frontmatter follows the Agent Skills specification", () => {
		const { data } = split(generated.get("SKILL.md") ?? "");
		expect(Object.keys(data).filter((key) => !FIELDS.has(key))).toEqual([]);
		const name = data.name;
		expect(typeof name).toBe("string");
		expect(name).toBe(reference.name);
		expect(name).toBe(skillDir(reference.name).split("/").at(-1));
		expect(String(name).length).toBeLessThanOrEqual(64);
		expect(String(name)).toMatch(/^[a-z0-9]+(?:-[a-z0-9]+)*$/);
		expect(String(name)).not.toMatch(/anthropic|claude/);
		const description = data.description;
		expect(typeof description).toBe("string");
		expect(String(description).length).toBeGreaterThan(0);
		expect(String(description).length).toBeLessThanOrEqual(1024);
		expect(String(description)).not.toMatch(/[<>]/);
		expect(String(description)).toContain("Use when");
	});

	test("SKILL.md stays small and links each reference file one level deep", () => {
		const { body } = split(generated.get("SKILL.md") ?? "");
		expect(body.split("\n").length).toBeLessThan(500);
		expect(body.length / 4).toBeLessThan(5000);
		const links = [
			...body.matchAll(/\]\(([^)#]+)\)/g),
		].map((match) => match[1] ?? "");
		const local = links.filter((link) => !/^[a-z]+:/.test(link));
		for (const link of local) {
			expect(link).toMatch(/^references\/[\w-]+\.md$/);
			expect(generated.has(link)).toBe(true);
		}
		expect(
			[
				...generated.keys(),
			].filter((file) => file !== "SKILL.md"),
		).toEqual([
			...new Set(local),
		]);
	});

	test("a reference file longer than 100 lines lists its contents first", () => {
		for (const [file, text] of generated) {
			if (file !== "SKILL.md" && text.split("\n").length > 100) {
				expect(text.split("\n").slice(0, 12).join("\n")).toMatch(/Contents/);
			}
		}
	});

	test("every in-page link points at a heading of its file", () => {
		for (const [file, text] of generated) {
			const headings = new Set(
				[
					...text.matchAll(/^#+ (.+)$/gm),
				].map((match) => slug((match[1] ?? "").replaceAll("`", ""))),
			);
			const missing = [
				...text.matchAll(/\]\(#([^)]+)\)/g),
			]
				.map((match) => match[1] ?? "")
				.filter((anchor) => !headings.has(anchor));
			expect(missing.map((anchor) => `${file}#${anchor}`)).toEqual([]);
		}
	});

	test("every function, event, option and value the skill names exists in the reference", () => {
		for (const [file, text] of generated) {
			expect(unknownNames(text).map((name) => `${file}: ${name}`)).toEqual([]);
		}
	});

	test("the name check finds a renamed function, option, value or event", () => {
		expect(unknownNames("Call `attachWindow(win)` with `forwardMouse: true`.")).toEqual([
			"attachWindow(win): attachWindow",
			"attachWindow(win): win",
			"forwardMouse: true: forwardMouse",
		]);
		expect(unknownNames('Use `reasons: ["asleep"]`, `wallpaper://gone` and `wallpaper:allow-everything`.')).toEqual([
			'reasons: ["asleep"]: "asleep"',
			"wallpaper://gone",
			"wallpaper:allow-everything",
		]);
		expect(
			unknownNames(
				'`attach({ windowLabel: "wallpaper", monitor })`, `wallpaper://attach-failed` and `wallpaper:default`',
			),
		).toEqual([]);
	});

	test("every outside name the check allows appears in the skill", () => {
		const text = [
			...generated.values(),
		].join("\n");
		expect(
			[
				...FOREIGN,
			].filter((name) => !text.includes(`\`${name}`) && !text.includes(`${name}(`) && !text.includes(`.${name}`)),
		).toEqual([]);
	});

	test("SKILL.md holds the support sentence on a line of its own, once", () => {
		const lines = (generated.get("SKILL.md") ?? "").split(/\r?\n/);
		expect(lines.filter((line) => line === SUPPORT)).toEqual([
			SUPPORT,
		]);
	});

	test("no file of the skill names a system, a desktop shell or a version of one outside the support sentence", () => {
		for (const [file, text] of generated) {
			expect(systemNamesInMarkdown(withoutLine(text, SUPPORT)).map((line) => `${file}:${line}`)).toEqual([]);
		}
	});

	test("the package ships the skill", () => {
		const pkg = JSON.parse(readFileSync(join(root, "package.json"), "utf8")) as {
			files: string[];
			scripts: Record<string, string>;
		};
		expect(pkg.files).toContain("skills");
		expect(pkg.scripts.skill).toBe("bun scripts/skill.ts");
	});
});
