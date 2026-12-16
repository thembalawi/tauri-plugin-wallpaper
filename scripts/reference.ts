import { mkdirSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";

import ts from "typescript";

export interface FieldReference {
	name: string;
	type: string;
	optional: boolean;
	doc: string;
	default: string | null;
}

export interface ParameterReference {
	name: string;
	type: string;
	optional: boolean;
	doc: string;
}

export interface FunctionReference {
	name: string;
	signature: string;
	doc: string;
	params: ParameterReference[];
	returns: string;
}

export interface ConstantReference {
	name: string;
	type: string;
	doc: string;
}

export interface TypeReference {
	name: string;
	kind: "interface" | "type";
	doc: string;
	definition: string | null;
	values: string[] | null;
	fields: FieldReference[];
}

export interface EventReference {
	name: string;
	constant: string;
	listener: string;
	doc: string;
	payload: string;
	fields: FieldReference[];
}

export interface Requirement {
	name: string;
	minimum: string;
	declared: string;
	file: string;
}

export interface Sample {
	id: string;
	title: string;
	file: string;
	language: "ts" | "rust" | "json";
	code: string;
}

export interface Permission {
	identifier: string;
	description: string;
	permissions: string[];
	allow: string[];
	deny: string[];
}

export interface Api {
	functions: FunctionReference[];
	constants: ConstantReference[];
	types: TypeReference[];
	events: EventReference[];
}

export interface Reference extends Api {
	name: string;
	version: string;
	requirements: Requirement[];
	capabilities: FieldReference[];
	permissions: Permission[];
	samples: Sample[];
}

const ROOT = join(import.meta.dir, "..");
const EVENTS = "WallpaperEvent";
const CAPABILITIES = "Capabilities";

const printer = ts.createPrinter({ removeComments: true });

function textOf(node: ts.TypeNode): string {
	return printer
		.printNode(ts.EmitHint.Unspecified, node, node.getSourceFile())
		.replace(/\s+/g, " ")
		.replace(/^\| /, "")
		.trim();
}

function valuesOf(node: ts.TypeNode): string[] | null {
	if (!ts.isUnionTypeNode(node)) {
		return null;
	}
	const values = node.types.map((member) =>
		ts.isLiteralTypeNode(member) && ts.isStringLiteral(member.literal) ? member.literal.text : null,
	);
	return values.every((value) => value !== null) ? values : null;
}

function docOf(symbol: ts.Symbol, checker: ts.TypeChecker): string {
	return ts.displayPartsToString(symbol.getDocumentationComment(checker)).trim();
}

function tagOf(symbol: ts.Symbol, checker: ts.TypeChecker, name: string): string | null {
	const tag = symbol.getJsDocTags(checker).find((t) => t.name === name);
	return tag === undefined ? null : ts.displayPartsToString(tag.text).trim();
}

function typeTextOf(symbol: ts.Symbol, checker: ts.TypeChecker): string {
	const declaration = symbol.valueDeclaration;
	if (
		declaration !== undefined &&
		(ts.isPropertySignature(declaration) ||
			ts.isParameter(declaration) ||
			ts.isPropertyDeclaration(declaration) ||
			ts.isVariableDeclaration(declaration)) &&
		declaration.type !== undefined
	) {
		return textOf(declaration.type);
	}
	return checker.typeToString(
		checker.getTypeOfSymbol(symbol),
		undefined,
		ts.TypeFormatFlags.NoTruncation | ts.TypeFormatFlags.UseAliasDefinedOutsideCurrentScope,
	);
}

function fieldsOf(type: ts.Type, checker: ts.TypeChecker): FieldReference[] {
	return checker
		.getPropertiesOfType(type)
		.map((property) => ({
			name: property.name,
			type: typeTextOf(property, checker),
			optional: (property.flags & ts.SymbolFlags.Optional) !== 0,
			doc: docOf(property, checker),
			default: tagOf(property, checker, "default"),
		}));
}

function functionOf(
	name: string,
	symbol: ts.Symbol,
	signature: ts.Signature,
	checker: ts.TypeChecker,
) {
	const params = signature.parameters.map((parameter) => {
		const declaration = parameter.valueDeclaration;
		return {
			name: parameter.name,
			type: typeTextOf(parameter, checker),
			optional:
				declaration !== undefined &&
				ts.isParameter(declaration) &&
				checker.isOptionalParameter(declaration),
			doc: docOf(parameter, checker),
		};
	});
	const returns = checker.typeToString(
		signature.getReturnType(),
		undefined,
		ts.TypeFormatFlags.NoTruncation,
	);
	return {
		name,
		signature: `${name}(${params.map((p) => `${p.name}${p.optional ? "?" : ""}: ${p.type}`).join(", ")}): ${returns}`,
		doc: docOf(symbol, checker),
		params,
		returns,
	};
}

function typeOf(symbol: ts.Symbol, checker: ts.TypeChecker): TypeReference {
	const declaration = symbol.declarations?.[0];
	if (declaration !== undefined && ts.isTypeAliasDeclaration(declaration)) {
		return {
			name: symbol.name,
			kind: "type",
			doc: docOf(symbol, checker),
			definition: textOf(declaration.type),
			values: valuesOf(declaration.type),
			fields: [],
		};
	}
	return {
		name: symbol.name,
		kind: "interface",
		doc: docOf(symbol, checker),
		definition: null,
		values: null,
		fields: fieldsOf(checker.getDeclaredTypeOfSymbol(symbol), checker),
	};
}

function payloadOf(
	node: ts.TypeNode,
	checker: ts.TypeChecker,
): { payload: string; fields: FieldReference[] } {
	return { payload: textOf(node), fields: fieldsOf(checker.getTypeFromTypeNode(node), checker) };
}

function eventsOf(
	events: ts.Symbol,
	listeners: readonly ts.Symbol[],
	checker: ts.TypeChecker,
): EventReference[] {
	return checker.getPropertiesOfType(checker.getTypeOfSymbol(events)).map((property) => {
		const value = checker.getTypeOfSymbol(property);
		if (!value.isStringLiteral()) {
			throw new Error(`${EVENTS}.${property.name} is not a string literal`);
		}
		const pattern = new RegExp(`\\b${EVENTS}\\.${property.name}\\b`);
		const listener = listeners.find((symbol) => {
			const declaration = symbol.valueDeclaration;
			return (
				declaration !== undefined &&
				ts.isVariableDeclaration(declaration) &&
				declaration.initializer !== undefined &&
				pattern.test(declaration.initializer.getText())
			);
		});
		const declaration = listener?.valueDeclaration;
		const initializer =
			declaration !== undefined && ts.isVariableDeclaration(declaration)
				? declaration.initializer
				: undefined;
		const handler =
			initializer !== undefined && ts.isArrowFunction(initializer)
				? initializer.parameters[0]?.type
				: undefined;
		const payload =
			handler !== undefined && ts.isFunctionTypeNode(handler)
				? handler.parameters[0]?.type
				: undefined;
		if (listener === undefined || payload === undefined) {
			throw new Error(
				`${EVENTS}.${property.name}: no exported listener \`(handler: (payload: T) => void)\` names it`,
			);
		}
		return {
			name: value.value,
			constant: property.name,
			listener: listener.name,
			doc: docOf(property, checker),
			...payloadOf(payload, checker),
		};
	});
}

function isFunctionConstant(symbol: ts.Symbol): boolean {
	const declaration = symbol.valueDeclaration;
	return (
		declaration !== undefined &&
		ts.isVariableDeclaration(declaration) &&
		declaration.initializer !== undefined &&
		(ts.isArrowFunction(declaration.initializer) ||
			ts.isFunctionExpression(declaration.initializer))
	);
}

export function apiOf(entry: string): Api {
	const config = ts.readConfigFile(join(ROOT, "tsconfig.json"), (path) => ts.sys.readFile(path));
	const { options } = ts.parseJsonConfigFileContent(config.config, ts.sys, ROOT);
	const program = ts.createProgram([entry], { ...options, noEmit: true });
	const problems = ts.getPreEmitDiagnostics(program);
	if (problems.length > 0) {
		throw new Error(
			ts.formatDiagnostics(problems, {
				getCanonicalFileName: (name) => name,
				getCurrentDirectory: () => ROOT,
				getNewLine: () => "\n",
			}),
		);
	}
	const checker = program.getTypeChecker();
	const source = program.getSourceFile(entry);
	const moduleSymbol = source === undefined ? undefined : checker.getSymbolAtLocation(source);
	if (moduleSymbol === undefined) {
		throw new Error(`${entry} is not a module`);
	}
	const api: Api = { functions: [], constants: [], types: [], events: [] };
	const functions: ts.Symbol[] = [];
	let events: ts.Symbol | undefined;
	for (const exported of checker.getExportsOfModule(moduleSymbol)) {
		const symbol =
			exported.flags & ts.SymbolFlags.Alias ? checker.getAliasedSymbol(exported) : exported;
		const name = exported.name;
		if (name === "default") {
			continue;
		}
		if (symbol.flags & (ts.SymbolFlags.Interface | ts.SymbolFlags.TypeAlias)) {
			api.types.push(typeOf(symbol, checker));
			continue;
		}
		const signature = checker.getTypeOfSymbol(symbol).getCallSignatures()[0];
		if (
			(symbol.flags & ts.SymbolFlags.Function || isFunctionConstant(symbol)) &&
			signature !== undefined
		) {
			api.functions.push(functionOf(name, symbol, signature, checker));
			functions.push(symbol);
		} else if (symbol.flags & ts.SymbolFlags.Variable) {
			if (name === EVENTS) {
				events = symbol;
			}
			api.constants.push({ name, type: typeTextOf(symbol, checker), doc: docOf(symbol, checker) });
		}
	}
	if (events !== undefined) {
		api.events = eventsOf(events, functions, checker);
	}
	return api;
}

export function undocumented(api: Api): string[] {
	const missing = new Set<string>();
	const fields = (owner: string, list: readonly FieldReference[]) => {
		for (const field of list) {
			if (field.doc === "") {
				missing.add(`${owner}: field ${field.name} has no doc comment`);
			}
		}
	};
	for (const fn of api.functions) {
		if (fn.doc === "") {
			missing.add(`function ${fn.name} has no doc comment`);
		}
	}
	for (const constant of api.constants) {
		if (constant.doc === "") {
			missing.add(`constant ${constant.name} has no doc comment`);
		}
	}
	for (const type of api.types) {
		if (type.doc === "") {
			missing.add(`type ${type.name} has no doc comment`);
		}
		fields(`type ${type.name}`, type.fields);
	}
	for (const event of api.events) {
		if (event.doc === "") {
			missing.add(`event ${event.name} has no doc comment`);
		}
		fields(`event ${event.name}`, event.fields);
	}
	return [...missing];
}

export function minimumOf(range: string): string {
	const match = /\d+(?:\.\d+)*/.exec(range);
	if (match === null) {
		throw new Error(`no version in the range ${range}`);
	}
	return match[0];
}

const LANGUAGES = { ".ts": "ts", ".rs": "rust" } as const;

function commentedSample(dir: string, file: string, extension: keyof typeof LANGUAGES): Sample {
	const [first = "", ...rest] = readFileSync(join(dir, file), "utf8")
		.replaceAll("\r\n", "\n")
		.split("\n");
	const title = /^\/\/ (\S.*)$/.exec(first)?.[1]?.trim();
	if (title === undefined) {
		throw new Error(`examples/docs/${file}: the first line must be a "// title" comment`);
	}
	while (rest[0] === "") {
		rest.shift();
	}
	return {
		id: file.slice(0, -extension.length),
		title,
		file: `examples/docs/${file}`,
		language: LANGUAGES[extension],
		code: rest.join("\n"),
	};
}

export function samplesOf(dir: string): Sample[] {
	const samples: Sample[] = [];
	for (const file of readdirSync(dir).sort()) {
		const extension = Object.keys(LANGUAGES).find((ext) => file.endsWith(ext)) as
			| keyof typeof LANGUAGES
			| undefined;
		if (extension !== undefined && file !== "build.rs") {
			samples.push(commentedSample(dir, file, extension));
		}
	}
	const capabilities = join(dir, "capabilities");
	for (const file of readdirSync(capabilities)
		.filter((name) => name.endsWith(".json"))
		.sort()) {
		const code = readFileSync(join(capabilities, file), "utf8").replaceAll("\r\n", "\n");
		const { description } = JSON.parse(code) as { description?: string };
		if (description === undefined || description === "") {
			throw new Error(
				`examples/docs/capabilities/${file}: a capability sample needs a description, its title`,
			);
		}
		samples.push({
			id: file.replace(/\.json$/, ""),
			title: description,
			file: `examples/docs/capabilities/${file}`,
			language: "json",
			code,
		});
	}
	const ids = samples.map((sample) => sample.id);
	const twice = ids.filter((id, index) => ids.indexOf(id) !== index);
	if (twice.length > 0) {
		throw new Error(`examples/docs: the sample ids ${twice.join(", ")} are used twice`);
	}
	return samples;
}

export function permissionsOf(root: string, plugin: string): Permission[] {
	const prefixed = (identifier: string) => `${plugin}:${identifier}`;
	const defaults = Bun.TOML.parse(
		readFileSync(join(root, "permissions", "default.toml"), "utf8"),
	) as { default: { description: string; permissions: string[] } };
	const permissions: Permission[] = [
		{
			identifier: prefixed("default"),
			description: defaults.default.description,
			permissions: defaults.default.permissions.map(prefixed),
			allow: [],
			deny: [],
		},
	];
	const commands = join(root, "permissions", "autogenerated", "commands");
	for (const file of readdirSync(commands)
		.filter((name) => name.endsWith(".toml"))
		.sort()) {
		const parsed = Bun.TOML.parse(readFileSync(join(commands, file), "utf8")) as {
			permission: {
				identifier: string;
				description: string;
				commands: { allow?: string[]; deny?: string[] };
			}[];
		};
		for (const permission of parsed.permission) {
			permissions.push({
				identifier: prefixed(permission.identifier),
				description: permission.description,
				permissions: [],
				allow: permission.commands.allow ?? [],
				deny: permission.commands.deny ?? [],
			});
		}
	}
	return permissions;
}

export function referenceOf(root: string = ROOT): Reference {
	const pkg = JSON.parse(readFileSync(join(root, "package.json"), "utf8")) as {
		name: string;
		version: string;
		peerDependencies?: Record<string, string>;
	};
	const cargo = Bun.TOML.parse(readFileSync(join(root, "Cargo.toml"), "utf8")) as {
		package: { name: string; "rust-version": string };
		dependencies: { tauri: { version: string } };
	};
	const api = apiOf(join(root, "lib", "main.ts"));
	const capabilities = api.types.find((type) => type.name === CAPABILITIES);
	if (capabilities === undefined) {
		throw new Error(`lib/main.ts does not export ${CAPABILITIES}`);
	}
	const requirement = (name: string, declared: string, file: string): Requirement => ({
		name,
		minimum: minimumOf(declared),
		declared,
		file,
	});
	return {
		name: pkg.name,
		version: pkg.version,
		requirements: [
			requirement("rust", cargo.package["rust-version"], "Cargo.toml"),
			requirement("tauri", cargo.dependencies.tauri.version, "Cargo.toml"),
			...Object.entries(pkg.peerDependencies ?? {}).map(([name, declared]) =>
				requirement(name, declared, "package.json"),
			),
		],
		...api,
		capabilities: capabilities.fields,
		// Tauri names a plugin's permissions after its crate: tauri-plugin-<name> becomes <name>:.
		permissions: permissionsOf(root, cargo.package.name.replace(/^tauri-plugin-/, "")),
		samples: samplesOf(join(root, "examples", "docs")),
	};
}

if (import.meta.main) {
	const out =
		process.argv[2] !== undefined ? resolve(process.argv[2]) : join(ROOT, "dist", "reference.json");
	const reference = referenceOf();
	const missing = undocumented(reference);
	if (missing.length > 0) {
		for (const line of missing) {
			process.stderr.write(`reference: ${line}\n`);
		}
		process.exit(1);
	}
	mkdirSync(dirname(out), { recursive: true });
	await Bun.write(out, `${JSON.stringify(reference, null, "\t")}\n`);
	console.log(`wrote ${out}`);
}
