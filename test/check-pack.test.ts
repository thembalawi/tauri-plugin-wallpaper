import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { packProblems, packTargets } from "../scripts/check-pack";

const pkg = JSON.parse(readFileSync(join(import.meta.dir, "..", "package.json"), "utf8")) as {
	exports: unknown;
	files: string[];
};
const skill = "package/skills/tauri-plugin-wallpaper/SKILL.md";

describe("check-pack", () => {
	test("names every exports condition of this package", () => {
		expect(packTargets(pkg)).toEqual([
			"dist/main.d.ts",
			"dist/main.js",
			"dist/reference.json",
			"package.json",
		]);
	});

	test("a tarball without the skills folder fails", () => {
		expect(pkg.files).toContain("skills");
		const complete = packTargets(pkg).map((path) => `package/${path}`);
		expect(packProblems(pkg, complete)).toEqual([
			"missing skills (named by package.json files)",
		]);
	});

	test("a tarball without dist/reference.json fails", () => {
		const complete = [
			...packTargets(pkg).map((path) => `package/${path}`),
			skill,
		];
		expect(
			packProblems(
				pkg,
				complete.filter((entry) => entry !== "package/dist/reference.json"),
			),
		).toEqual([
			"missing dist/reference.json (named by package.json exports or bin)",
		]);
	});

	test("a tarball without the declarations fails; a complete one passes", () => {
		const complete = [
			...packTargets(pkg).map((path) => `package/${path}`),
			skill,
		];
		expect(packProblems(pkg, complete)).toEqual([]);
		expect(
			packProblems(
				pkg,
				complete.filter((entry) => entry !== "package/dist/main.d.ts"),
			),
		).toEqual([
			"missing dist/main.d.ts (named by package.json exports or bin)",
		]);
	});

	test("a source map in the tarball fails", () => {
		const complete = [
			...packTargets(pkg).map((path) => `package/${path}`),
			skill,
		];
		expect(
			packProblems(pkg, [
				...complete,
				"package/dist/main.js.map",
			]),
		).toEqual([
			"ships the source map dist/main.js.map",
		]);
	});

	test("a string bin counts too", () => {
		expect(
			packTargets({
				bin: "./bin/x.js",
				exports: {
					".": {
						import: {
							types: "./a.d.ts",
							default: "./a.js",
						},
					},
				},
			}),
		).toEqual([
			"a.d.ts",
			"a.js",
			"bin/x.js",
		]);
	});
});
