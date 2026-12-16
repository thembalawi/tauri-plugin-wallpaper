import { rmSync } from "node:fs";
import { $ } from "bun";

interface PackageJson {
	exports: Record<
		string,
		| string
		| {
				types: string;
				default: string;
		  }
	>;
}

function sourceOf(output: string): string {
	const match = /^\.\/dist\/(.+)\.js$/.exec(output);
	if (match === null) {
		throw new Error(`package.json: ${output} is not a ./dist/<name>.js output`);
	}
	return `lib/${match[1]}.ts`;
}

const pkg = (await Bun.file("package.json").json()) as PackageJson;
const codeExports = Object.values(pkg.exports).filter((entry) => typeof entry !== "string");
const entries = codeExports.map((entry) => sourceOf(entry.default));

rmSync("dist", {
	recursive: true,
	force: true,
});

const result = await Bun.build({
	entrypoints: [
		...new Set(entries),
	],
	root: "lib",
	outdir: "dist",
	format: "esm",
	target: "browser",
	external: [
		"@tauri-apps/api",
		"@tauri-apps/api/*",
	],
	minify: false,
	sourcemap: "none",
});
if (!result.success) {
	for (const log of result.logs) {
		console.error(log);
	}
	process.exit(1);
}

const tsconfig = "dist/tsconfig.entries.json";
await Bun.write(
	tsconfig,
	JSON.stringify({
		extends: "../tsconfig.build.json",
		include: entries.map((entry) => `../${entry}`),
	}),
);
try {
	await $`bunx --bun tsc -p ${tsconfig}`;
} finally {
	rmSync(tsconfig, {
		force: true,
	});
}

for (const entry of codeExports) {
	for (const file of [
		entry.default,
		entry.types,
	]) {
		if (!(await Bun.file(file).exists())) {
			console.error(`build: ${file} (package.json exports) was not produced`);
			process.exit(1);
		}
	}
}

console.log("built dist/");
