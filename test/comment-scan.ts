/**
 * Reads the comments of a source file: the scanner behind `test/comments.test.ts`.
 *
 * TypeScript and JavaScript go through the compiler's own trivia scanner, Rust through a small lexer that knows
 * strings, raw strings and char literals, `#` languages (YAML, TOML, shell) line by line outside quotes, CSS and HTML by
 * their comment markers. Only the comment text is returned, without its markers. The reason of a Rust
 * `#[ignore = "..."]` attribute counts as a comment: the test runner prints it.
 */

import ts from "typescript";

/** One comment: its text without markers, and the lines it starts and ends on (1-based). */
export type Comment = {
	text: string;
	line: number;
	endLine: number;
};

/** The extensions this scanner reads. */
export const SCANNED = /\.(?:ts|tsx|mts|cts|js|cjs|mjs|rs|ya?ml|toml|sh|css|html)$/;

function lineStarts(source: string): number[] {
	const starts = [
		0,
	];
	for (let index = 0; index < source.length; index += 1) {
		if (source[index] === "\n") {
			starts.push(index + 1);
		}
	}
	return starts;
}

function lineAt(starts: readonly number[], offset: number): number {
	let low = 0;
	let high = starts.length - 1;
	while (low < high) {
		const mid = (low + high + 1) >> 1;
		if ((starts[mid] ?? 0) <= offset) {
			low = mid;
		} else {
			high = mid - 1;
		}
	}
	return low + 1;
}

function blockText(raw: string): string {
	return raw
		.replace(/^\/\*+/, "")
		.replace(/\*+\/$/, "")
		.split("\n")
		.map((line) => line.replace(/^\s*\*?\s?/, ""))
		.join("\n")
		.trim();
}

function scriptComments(path: string, source: string): Comment[] {
	const kind = path.endsWith(".tsx")
		? ts.ScriptKind.TSX
		: /\.[cm]?ts$/.test(path)
			? ts.ScriptKind.TS
			: ts.ScriptKind.JS;
	const file = ts.createSourceFile(path, source, ts.ScriptTarget.Latest, true, kind);
	const starts = lineStarts(source);
	const found = new Map<number, ts.CommentRange>();
	const add = (ranges: ts.CommentRange[] | undefined) => {
		for (const range of ranges ?? []) {
			found.set(range.pos, range);
		}
	};
	const visit = (node: ts.Node) => {
		if (node.kind !== ts.SyntaxKind.JsxText) {
			add(ts.getLeadingCommentRanges(source, node.getFullStart()));
			add(ts.getTrailingCommentRanges(source, node.end));
		}
		for (const child of node.getChildren(file)) {
			visit(child);
		}
	};
	visit(file);
	return [
		...found.values(),
	]
		.sort((a, b) => a.pos - b.pos)
		.map((range) => {
			const raw = source.slice(range.pos, range.end);
			const text = range.kind === ts.SyntaxKind.SingleLineCommentTrivia ? raw.replace(/^\/\/\s?/, "") : blockText(raw);
			return {
				text,
				line: lineAt(starts, range.pos),
				endLine: lineAt(starts, Math.max(range.pos, range.end - 1)),
			};
		});
}

const IGNORE_REASON = /^#\[\s*ignore\s*=\s*"/;

function rustComments(source: string): Comment[] {
	const starts = lineStarts(source);
	const out: Comment[] = [];
	let index = 0;
	while (index < source.length) {
		const char = source[index] as string;
		const next = source[index + 1];
		if (char === "/" && next === "/") {
			let end = source.indexOf("\n", index);
			end = end === -1 ? source.length : end;
			const raw = source.slice(index, end).replace(/\r$/, "");
			out.push({
				text: raw.replace(/^\/\/[/!]?\s?/, ""),
				line: lineAt(starts, index),
				endLine: lineAt(starts, index),
			});
			index = end;
		} else if (char === "/" && next === "*") {
			let depth = 1;
			let cursor = index + 2;
			while (cursor < source.length && depth > 0) {
				if (source.startsWith("/*", cursor)) {
					depth += 1;
					cursor += 2;
				} else if (source.startsWith("*/", cursor)) {
					depth -= 1;
					cursor += 2;
				} else {
					cursor += 1;
				}
			}
			out.push({
				text: blockText(source.slice(index, cursor)),
				line: lineAt(starts, index),
				endLine: lineAt(starts, cursor - 1),
			});
			index = cursor;
		} else if (char === "#" && IGNORE_REASON.test(source.slice(index, index + 40))) {
			const open = source.indexOf('"', index);
			let cursor = open + 1;
			while (cursor < source.length && source[cursor] !== '"') {
				cursor += source[cursor] === "\\" ? 2 : 1;
			}
			out.push({
				text: source.slice(open + 1, cursor),
				line: lineAt(starts, open),
				endLine: lineAt(starts, Math.max(open, cursor - 1)),
			});
			index = cursor + 1;
		} else if (char === "r" && /^r#*"/.test(source.slice(index, index + 40)) && !/[\w]/.test(source[index - 1] ?? "")) {
			const hashes = /^r(#*)"/.exec(source.slice(index, index + 40))?.[1] ?? "";
			const close = `"${hashes}`;
			const end = source.indexOf(close, index + 2 + hashes.length);
			index = end === -1 ? source.length : end + close.length;
		} else if (char === '"') {
			let cursor = index + 1;
			while (cursor < source.length && source[cursor] !== '"') {
				cursor += source[cursor] === "\\" ? 2 : 1;
			}
			index = cursor + 1;
		} else if (char === "'") {
			const literal = /^'(?:\\(?:u\{[0-9a-fA-F_]+\}|x[0-9a-fA-F]{2}|.)|[^\\'])'/.exec(source.slice(index, index + 12));
			index += literal === null ? 1 : literal[0].length;
		} else {
			index += 1;
		}
	}
	return out;
}

function hashComments(source: string): Comment[] {
	const out: Comment[] = [];
	source.split(/\r?\n/).forEach((line, index) => {
		let quote: string | null = null;
		for (let cursor = 0; cursor < line.length; cursor += 1) {
			const char = line[cursor] as string;
			if (quote !== null) {
				if (char === "\\" && quote === '"') {
					cursor += 1;
				} else if (char === quote) {
					quote = null;
				}
			} else if (char === '"' || char === "'") {
				quote = char;
			} else if (char === "#" && (cursor === 0 || /\s/.test(line[cursor - 1] as string))) {
				out.push({
					text: line.slice(cursor + 1).replace(/^\s/, ""),
					line: index + 1,
					endLine: index + 1,
				});
				break;
			}
		}
	});
	return out.filter((comment) => !(comment.line === 1 && comment.text.startsWith("!")));
}

function patternComments(source: string, pattern: RegExp, strip: (raw: string) => string): Comment[] {
	const starts = lineStarts(source);
	return [
		...source.matchAll(pattern),
	].map((match) => ({
		text: strip(match[0]),
		line: lineAt(starts, match.index),
		endLine: lineAt(starts, match.index + match[0].length - 1),
	}));
}

/** Every comment of a file, by its extension; an unknown extension has none. */
export function commentsOf(path: string, source: string): Comment[] {
	if (/\.(?:[cm]?ts|tsx|[cm]?js)$/.test(path)) {
		return scriptComments(path, source);
	}
	if (path.endsWith(".rs")) {
		return rustComments(source);
	}
	if (/\.(?:ya?ml|toml|sh)$/.test(path)) {
		return hashComments(source);
	}
	if (path.endsWith(".css")) {
		return patternComments(source, /\/\*[\s\S]*?\*\//g, blockText);
	}
	if (path.endsWith(".html")) {
		const html = patternComments(source, /<!--[\s\S]*?-->/g, (raw) => raw.replace(/^<!--|-->$/g, "").trim());
		const embedded = [
			...source.matchAll(/<script\b[^>]*>([\s\S]*?)<\/script>/g),
		].flatMap((match) => {
			const offset = match.index + match[0].indexOf(">") + 1;
			const before = source.slice(0, offset).split("\n").length - 1;
			return scriptComments("inline.js", match[1] ?? "").map((comment) => ({
				...comment,
				line: comment.line + before,
				endLine: comment.endLine + before,
			}));
		});
		const styles = [
			...source.matchAll(/<style\b[^>]*>([\s\S]*?)<\/style>/g),
		].flatMap((match) => {
			const offset = match.index + match[0].indexOf(">") + 1;
			const before = source.slice(0, offset).split("\n").length - 1;
			return patternComments(match[1] ?? "", /\/\*[\s\S]*?\*\//g, blockText).map((comment) => ({
				...comment,
				line: comment.line + before,
				endLine: comment.endLine + before,
			}));
		});
		return [
			...html,
			...embedded,
			...styles,
		].sort((a, b) => a.line - b.line);
	}
	return [];
}

export const META_PATTERNS: readonly RegExp[] = [
	/\bowner\b/i,
	/\brulings?\b/i,
	/\bClaude\b/,
	/\bCLAUDE\.md\b/,
	/\breview(?:s|ed|er|ers)?\b/i,
	/\bfindings?\b/i,
	/\bstages? \d\b/i,
	/\b[ULS]\d+\b/,
	/\bwithout a (real )?(Mac|device)\b/i,
	/\bnot tried on\b/i,
	/\bunverified\b/i,
	/\bno Mac here\b/i,
	/\bnever run on\b/i,
	/\bnot exercised\b/i,
	/\bxvfb/i,
	/\bWSLg?\b/,
	/\bXephyr\b/i,
	/\binvisible\b/i,
	/\bcross-compil/i,
	/\/mnt\//,
	/\b(?:the|our|a|this|that) lab\b/i,
	/(?<![\w:/`])lab measured\b/i,
];

function matches(pattern: RegExp, text: string, next: string | undefined): boolean {
	if (pattern.test(text)) {
		return true;
	}
	if (next === undefined) {
		return false;
	}
	const own = text.replace(/\s+/g, " ");
	const found = pattern.exec(`${own} ${next.replace(/\s+/g, " ")}`);
	return found !== null && found.index < own.length;
}

/**
 * Comments that hold a meta word for a reason of their own, as `path:line` to the word it may keep. Empty: no comment in
 * either repo needs one. Add an entry here, with the reason, only when a code term collides.
 */
export const ALLOWED: Readonly<Record<string, string>> = {};

/** `path:line: text` for every comment of a file that matches a meta pattern and is not allowed. */
export function metaComments(path: string, source: string): string[] {
	const comments = commentsOf(path, source);
	return comments
		.filter((comment, position) => {
			const following = comments[position + 1];
			const next = following !== undefined && following.line === comment.endLine + 1 ? following.text : undefined;
			return META_PATTERNS.some((pattern) => matches(pattern, comment.text, next));
		})
		.filter((comment) => ALLOWED[`${path}:${comment.line}`] === undefined)
		.map((comment) => `${path}:${comment.line}: ${comment.text.split("\n")[0]}`);
}
