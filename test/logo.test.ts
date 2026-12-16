import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const SVG = readFileSync(join(import.meta.dir, "..", "media", "logo.svg"), "utf8");

const INK = "#121315";

const PAPER = "#F2EFEA";

const ELEMENT = /<(\w+)\b([^>]*)\/>/g;

const ATTRIBUTE = /([\w-]+)="([^"]*)"/g;

const elements = [
	...SVG.matchAll(ELEMENT),
].map((match) => ({
	name: match[1],
	attributes: Object.fromEntries(
		[
			...(match[2] ?? "").matchAll(ATTRIBUTE),
		].map((attribute) => [
			attribute[1],
			attribute[2],
		]),
	),
}));

const channel = (value: number): number => {
	const unit = value / 255;
	return unit <= 0.040_45 ? unit / 12.92 : ((unit + 0.055) / 1.055) ** 2.4;
};

function luminance(hex: string): number {
	const [r, g, b] = [
		1,
		3,
		5,
	].map((at) => channel(Number.parseInt(hex.slice(at, at + 2), 16)));
	return 0.2126 * (r ?? 0) + 0.7152 * (g ?? 0) + 0.0722 * (b ?? 0);
}

function contrast(a: string, b: string): number {
	const [high, low] = [
		luminance(a),
		luminance(b),
	].sort((x, y) => y - x);
	return ((high ?? 0) + 0.05) / ((low ?? 0) + 0.05);
}

describe("media/logo.svg", () => {
	test("is one 96-unit ink tile and fill-only paths", () => {
		expect(SVG).toContain('viewBox="0 0 96 96"');

		const [tile, ...shapes] = elements;

		expect(tile).toEqual({
			name: "rect",
			attributes: {
				width: "96",
				height: "96",
				fill: INK,
			},
		});
		expect(shapes.length).toBeGreaterThan(0);
		for (const shape of shapes) {
			expect(shape.name).toBe("path");
			expect(Object.keys(shape.attributes)).toEqual([
				"fill",
				"d",
			]);
		}
	});

	test("every coordinate sits on the 6-unit module", () => {
		const numbers = [
			...SVG.matchAll(/ d="([^"]+)"/g),
		]
			.flatMap((match) => (match[1] ?? "").match(/\d+/g) ?? [])
			.map(Number);

		expect(numbers.length).toBeGreaterThan(0);
		for (const value of numbers) {
			expect(value % 6).toBe(0);
		}
	});

	test("has paper and one accent, 4.5:1 on ink", () => {
		const fills = new Set(elements.slice(1).map((shape) => shape.attributes.fill ?? ""));

		expect(fills.has(PAPER)).toBe(true);

		const accents = [
			...fills,
		].filter((fill) => fill !== PAPER);

		expect(accents).toEqual([
			"#B5D33D",
		]);
		for (const accent of accents) {
			expect(contrast(accent, INK)).toBeGreaterThanOrEqual(4.5);
		}
	});
});
