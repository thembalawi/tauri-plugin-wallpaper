export const TEST_SETUP_WORDS: readonly RegExp[] = [
	/\bxvfb/gi,
	/\bheadless\b/gi,
	/\blab\b/gi,
	/\bWSL/g,
	/\bxephyr/gi,
	/not\s+exercised/gi,
	/not\s+tried/gi,
	/\bunverified\b/gi,
	/\binvisible\b/gi,
	/virtual\s+(?:display|screen|desktop)/gi,
	/without\s+a\s+(?:real\s+)?(?:Mac|device|desktop)/gi,
	/\bcross-compil/gi,
	/\/mnt\//g,
	/\bblind\b/gi,
];

export function testSetupWords(text: string): string[] {
	const hits = TEST_SETUP_WORDS.flatMap((word) =>
		[
			...text.matchAll(word),
		].map((match) => ({
			at: match.index,
			found: match[0].replace(/\s+/g, " "),
		})),
	);
	return hits.sort((a, b) => a.at - b.at).map(({ at, found }) => `${text.slice(0, at).split("\n").length}: ${found}`);
}
