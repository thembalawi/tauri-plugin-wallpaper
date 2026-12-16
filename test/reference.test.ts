import { describe, expect, test } from "bun:test";
import { mkdtempSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { apiOf, minimumOf, referenceOf, undocumented } from "../scripts/reference";
import { systemNamesIn } from "./system-names";

const root = join(import.meta.dir, "..");
const read = (...parts: string[]) => readFileSync(join(root, ...parts), "utf8");
const pkg = JSON.parse(read("package.json")) as {
	version: string;
	peerDependencies: Record<string, string>;
};
const main = read("lib", "main.ts");
const reference = referenceOf();

function fixture(lines: string[]): string {
	const entry = join(mkdtempSync(join(tmpdir(), "reference-")), "entry.ts");
	writeFileSync(entry, `${lines.join("\n")}\n`);
	return entry;
}

describe("reference", () => {
	test("every exported function, constant, type, field and event has a doc comment", () => {
		expect(undocumented(reference)).toEqual([]);
	});

	test("no description names a system, a desktop shell or a version of one", () => {
		expect(systemNamesIn(reference)).toEqual([]);
	});

	test("the system-name check finds a name in a description, a sample comment and a nested field", () => {
		for (const name of [
			"Windows",
			"on windows 11",
			"macOS",
			"X11",
			"Wayland",
			"Explorer took it",
			"24H2",
			"the Win+D key",
			"\\\\.\\DISPLAY1",
			"GNOME and KDE",
		]) {
			expect(
				systemNamesIn({
					doc: name,
				}),
			).toHaveLength(1);
		}
		expect(
			systemNamesIn({
				types: [
					{
						name: "T",
						fields: [
							{
								name: "f",
								doc: "Only on Linux.",
							},
						],
					},
				],
			}),
		).toEqual([
			".types[T].fields[f].doc: Only on Linux.",
		]);
		expect(
			systemNamesIn({
				samples: [
					{
						id: "s",
						code: "const x = 1; // runs on Windows\n",
					},
				],
			}),
		).toHaveLength(1);
		expect(
			systemNamesIn({
				samples: [
					{
						id: "s",
						code: "const windows = 1; // the attached windows\n",
					},
				],
			}),
		).toEqual([]);
		for (const clean of [
			"the attached windows on this monitor",
			"a BrowserWindow",
			"the desktop shell",
			"where `capabilities().mode` is `raised`",
		]) {
			expect(
				systemNamesIn({
					doc: clean,
				}),
			).toEqual([]);
		}
		expect(
			systemNamesIn({
				name: "Windows",
				signature: "x(): Windows",
				type: "Windows",
			}),
		).toEqual([]);
	});

	test("names every exported function of lib/main.ts", () => {
		const functions = [
			...main.matchAll(/^export const (\w+) = \(/gm),
		].map((match) => match[1] ?? "");
		expect(reference.functions.map((fn) => fn.name)).toEqual(functions);
		expect(reference.constants.map((constant) => constant.name)).toEqual([
			"WallpaperEvent",
		]);
	});

	test("carries every event the Rust side emits, each with its listener and payload", () => {
		const emitted = [
			...read("src", "desktop.rs").matchAll(/^pub const EVENT_\w+: &str = "([^"]+)";/gm),
		].map((match) => match[1] ?? "");
		expect(emitted.length).toBeGreaterThan(0);
		expect(reference.events.map((event) => event.name).sort()).toEqual(emitted.sort());
		const lost = reference.events.find((event) => event.name === "wallpaper://lost");
		expect(lost).toMatchObject({
			constant: "Lost",
			listener: "onLost",
			payload: "LostEventPayload",
		});
		expect(lost?.fields.map((field) => field.name)).toEqual([
			"windowLabel",
			"cause",
		]);
	});

	test("carries the version, the Rust, Tauri and @tauri-apps/api minimums and the capabilities fields", () => {
		const cargo = Bun.TOML.parse(read("Cargo.toml")) as {
			package: {
				version: string;
				"rust-version": string;
			};
			dependencies: {
				tauri: {
					version: string;
				};
			};
		};
		expect(reference.name).toBe("tauri-plugin-wallpaper");
		expect(reference.version).toBe(pkg.version);
		expect(reference.version).toBe(cargo.package.version);
		const api = pkg.peerDependencies["@tauri-apps/api"] ?? "";
		expect(reference.requirements).toEqual([
			{
				name: "rust",
				minimum: cargo.package["rust-version"],
				declared: cargo.package["rust-version"],
				file: "Cargo.toml",
			},
			{
				name: "tauri",
				minimum: minimumOf(cargo.dependencies.tauri.version),
				declared: cargo.dependencies.tauri.version,
				file: "Cargo.toml",
			},
			{
				name: "@tauri-apps/api",
				minimum: minimumOf(api),
				declared: api,
				file: "package.json",
			},
		]);
		expect(reference.capabilities.map((field) => field.name)).toContain("attach");
		expect(reference.capabilities).toEqual(reference.types.find((type) => type.name === "Capabilities")?.fields ?? []);
	});

	test("lists the default set and an allow and a deny permission for every command in build.rs", () => {
		const block = /const COMMANDS: &\[&str\] = &\[([^\]]*)\]/.exec(read("build.rs"))?.[1] ?? "";
		const commands = [
			...block.matchAll(/"(\w+)"/g),
		].map((match) => match[1] ?? "");
		expect(commands.length).toBeGreaterThan(0);
		const identifiers = reference.permissions.map((permission) => permission.identifier);
		const defaults = reference.permissions.find((permission) => permission.identifier === "wallpaper:default");
		for (const command of commands) {
			const kebab = command.replaceAll("_", "-");
			expect(identifiers).toContain(`wallpaper:allow-${kebab}`);
			expect(identifiers).toContain(`wallpaper:deny-${kebab}`);
			expect(defaults?.permissions).toContain(`wallpaper:allow-${kebab}`);
			expect(reference.permissions.find((p) => p.identifier === `wallpaper:allow-${kebab}`)?.allow).toEqual([
				command,
			]);
		}
	});

	test("prints signatures as written", () => {
		expect(reference.functions.find((fn) => fn.name === "attach")?.signature).toBe(
			"attach(windowLabelOrOptions?: WindowLabel | AttachOptions): Promise<unknown>",
		);
		expect(reference.functions.find((fn) => fn.name === "onLost")?.signature).toBe(
			"onLost(handler: (payload: LostEventPayload) => void): Promise<UnlistenFn>",
		);
		expect(reference.types.find((type) => type.name === "VisibilityReason")?.values).toEqual([
			"fullscreen",
			"covered",
			"locked",
			"displayOff",
			"onBattery",
			"batterySaver",
			"remoteSession",
		]);
	});

	test("an undocumented function, field or event is named", () => {
		const entry = fixture([
			"export const bare = (): void => {};",
			"/** Documented. */",
			"export interface Thing {",
			"\t/** Documented. */",
			"\tsaid: number;",
			"\tunsaid: string;",
			"}",
			"/** Events. */",
			"export const WallpaperEvent = {",
			'\tQuiet: "x://quiet",',
			"} as const;",
			"/** Listens. */",
			"export const onQuiet = (handler: (payload: Thing) => void): string => {",
			"\tvoid handler;",
			"\treturn WallpaperEvent.Quiet;",
			"};",
		]);
		expect(undocumented(apiOf(entry))).toEqual([
			"function bare has no doc comment",
			"type Thing: field unsaid has no doc comment",
			"event x://quiet has no doc comment",
			"event x://quiet: field unsaid has no doc comment",
		]);
	});

	test("an event no listener names fails", () => {
		const entry = fixture([
			"/** Events. */",
			"export const WallpaperEvent = {",
			"\t/** Nobody listens. */",
			'\tOrphan: "x://orphan",',
			"} as const;",
		]);
		expect(() => apiOf(entry)).toThrow("WallpaperEvent.Orphan: no exported listener");
	});

	test("embeds every sample of examples/docs by id, with its title line removed", () => {
		const dir = join(root, "examples", "docs");
		const files = [
			...readdirSync(dir)
				.filter((file) => (file.endsWith(".ts") || file.endsWith(".rs")) && file !== "build.rs")
				.sort()
				.map((file) => `examples/docs/${file}`),
			...readdirSync(join(dir, "capabilities"))
				.filter((file) => file.endsWith(".json"))
				.sort()
				.map((file) => `examples/docs/capabilities/${file}`),
		];
		expect(reference.samples.map((sample) => sample.file)).toEqual(files);
		for (const sample of reference.samples) {
			const text = read(sample.file);
			if (sample.language === "json") {
				expect(sample.code).toBe(text);
				expect(sample.title).toBe(
					(
						JSON.parse(text) as {
							description: string;
						}
					).description,
				);
			} else {
				expect(`// ${sample.title}\n\n${sample.code}`).toBe(text);
			}
		}
		expect(reference.samples.map((sample) => sample.id)).toEqual([
			"first-wallpaper",
			"hide-icons",
			"one-per-monitor",
			"pause-when-hidden",
			"recreate-after-lost",
			"rust-setup",
			"wallpaper-image",
			"wallpaper-capability",
		]);
	});

	test("every Rust sample is a binary of the docs crate, so cargo check compiles it", () => {
		const manifest = Bun.TOML.parse(read("examples", "docs", "Cargo.toml")) as {
			bin: {
				path: string;
			}[];
		};
		const rust = reference.samples
			.filter((sample) => sample.language === "rust")
			.map((sample) => sample.file.replace("examples/docs/", ""));
		expect(manifest.bin.map((bin) => bin.path).sort()).toEqual(rust.sort());
	});

	test("the capability sample grants the plugin's default set", () => {
		const capability = reference.samples.find((sample) => sample.language === "json");
		expect(
			(
				JSON.parse(capability?.code ?? "{}") as {
					permissions: string[];
				}
			).permissions,
		).toContain("wallpaper:default");
	});

	test("scripts/reference.ts writes it", async () => {
		const out = join(mkdtempSync(join(tmpdir(), "reference-")), "reference.json");
		const proc = Bun.spawn(
			[
				process.execPath,
				join(root, "scripts", "reference.ts"),
				out,
			],
			{
				stdout: "pipe",
				stderr: "pipe",
			},
		);
		const [, stderr, exitCode] = await Promise.all([
			new Response(proc.stdout).text(),
			new Response(proc.stderr).text(),
			proc.exited,
		]);
		expect(stderr).toBe("");
		expect(exitCode).toBe(0);
		const written = JSON.parse(readFileSync(out, "utf8"));
		expect(written).toEqual(JSON.parse(JSON.stringify(reference)));
		expect(systemNamesIn(written)).toEqual([]);
	});
});
