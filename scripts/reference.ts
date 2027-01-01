import { mkdirSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";

import {
	type Expression,
	isArrowFunction,
	isFunctionExpression,
	isFunctionTypeNode,
	isLiteralTypeNode,
	isParameterDeclaration,
	isPropertyDeclaration,
	isPropertySignatureDeclaration,
	isStringLiteral,
	isTypeAliasDeclaration,
	isUnionTypeNode,
	isVariableDeclaration,
	type TypeNode,
} from "typescript/ast";
import {
	API,
	type Checker,
	formatDiagnostics,
	type Signature,
	SignatureKind,
	type Symbol,
	SymbolFlags,
	type Type,
	TypeFormatFlags,
	isStringLiteralType,
} from "typescript/async";
import { type FileSystemCallbacks, serverFS } from "typescript/fs";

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
const LIB = join(ROOT, "lib").replaceAll("\\", "/");
const EVENTS = "WallpaperEvent";
const CAPABILITIES = "Capabilities";

const COMMENT_PATTERN = /\/\*[\s\S]*?\*\/|\/\/[^\n]*/g;

// The compiler prints `{@link name}` as `name`, and the readers of reference.json need the mark: the files are
// handed to it with another one of the same length, put back in what it prints.
const LINK_MARK = "{@link ";
const HELD_LINK_MARK = "{#link ";

const LINKS_KEPT: FileSystemCallbacks = {
	directoryExists: serverFS.useOS,
	fileExists: serverFS.useOS,
	getAccessibleEntries: serverFS.useOS,
	readFile: (path) =>
		path.startsWith(`${LIB}/`)
			? readFileSync(path, "utf8").replaceAll(LINK_MARK, HELD_LINK_MARK)
			: serverFS.useOS,
	realpath: serverFS.useOS,
	stat: serverFS.useOS,
	writeFile: serverFS.useOS,
	removeFile: serverFS.useOS,
};

function writtenOf(text: string): string {
	return text.replaceAll(HELD_LINK_MARK, LINK_MARK).trim();
}

interface Opened {
	api: API;
	checker: Checker;
}

async function textOf(node: TypeNode, { api }: Opened): Promise<string> {
	const text = await api.printer.printNode(node);
	return text
		.replace(COMMENT_PATTERN, " ")
		.replace(/\s+/g, " ")
		.replace(/^ ?\| /, "")
		.trim();
}

function valuesOf(node: TypeNode): string[] | null {
	if (!isUnionTypeNode(node)) {
		return null;
	}
	const values = node.types.map((member) =>
		isLiteralTypeNode(member) && isStringLiteral(member.literal) ? member.literal.text : null,
	);
	return values.every((value) => value !== null) ? values : null;
}

async function docOf(symbol: Symbol, { checker }: Opened): Promise<string> {
	return writtenOf(await symbol.getDocumentationComment(checker));
}

async function tagOf(symbol: Symbol, { checker }: Opened, name: string): Promise<string | null> {
	const tags = await symbol.getJsDocTags(checker);
	const tag = tags.find((t) => t.name === name);
	return tag === undefined ? null : writtenOf(tag.text ?? "");
}

async function typeTextOf(symbol: Symbol, opened: Opened): Promise<string> {
	const { checker } = opened;
	const declaration = await symbol.valueDeclaration?.resolve();
	if (
		declaration !== undefined &&
		(isPropertySignatureDeclaration(declaration) ||
			isParameterDeclaration(declaration) ||
			isPropertyDeclaration(declaration) ||
			isVariableDeclaration(declaration)) &&
		declaration.type !== undefined
	) {
		return await textOf(declaration.type, opened);
	}
	return await checker.typeToString(
		await checker.getTypeOfSymbol(symbol),
		undefined,
		TypeFormatFlags.NoTruncation | TypeFormatFlags.UseAliasDefinedOutsideCurrentScope,
	);
}

async function fieldsOf(type: Type, opened: Opened): Promise<FieldReference[]> {
	const fields: FieldReference[] = [];
	for (const property of await opened.checker.getPropertiesOfType(type)) {
		fields.push({
			name: property.name,
			type: await typeTextOf(property, opened),
			optional: (property.flags & SymbolFlags.Optional) !== 0,
			doc: await docOf(property, opened),
			default: await tagOf(property, opened, "default"),
		});
	}
	return fields;
}

async function functionOf(
	name: string,
	symbol: Symbol,
	signature: Signature,
	opened: Opened,
): Promise<FunctionReference> {
	const { checker } = opened;
	const params: ParameterReference[] = [];
	for (const parameter of await signature.getParameters()) {
		const declaration = await parameter.valueDeclaration?.resolve();
		params.push({
			name: parameter.name,
			type: await typeTextOf(parameter, opened),
			optional:
				declaration !== undefined &&
				isParameterDeclaration(declaration) &&
				(await checker.isOptionalParameter(declaration)),
			doc: await docOf(parameter, opened),
		});
	}
	const returns = await checker.typeToString(
		await checker.getReturnTypeOfSignature(signature),
		undefined,
		TypeFormatFlags.NoTruncation,
	);
	return {
		name,
		signature: `${name}(${params.map((p) => `${p.name}${p.optional ? "?" : ""}: ${p.type}`).join(", ")}): ${returns}`,
		doc: await docOf(symbol, opened),
		params,
		returns,
	};
}

async function typeOf(symbol: Symbol, opened: Opened): Promise<TypeReference> {
	const declaration = await symbol.declarations[0]?.resolve();
	const doc = await docOf(symbol, opened);
	if (declaration !== undefined && isTypeAliasDeclaration(declaration)) {
		return {
			name: symbol.name,
			kind: "type",
			doc,
			definition: await textOf(declaration.type, opened),
			values: valuesOf(declaration.type),
			fields: [],
		};
	}
	return {
		name: symbol.name,
		kind: "interface",
		doc,
		definition: null,
		values: null,
		fields: await fieldsOf(await opened.checker.getDeclaredTypeOfSymbol(symbol), opened),
	};
}

interface Listener {
	name: string;
	initializer: Expression;
}

async function initializerOf(symbol: Symbol): Promise<Expression | undefined> {
	const declaration = await symbol.valueDeclaration?.resolve();
	return declaration !== undefined && isVariableDeclaration(declaration)
		? declaration.initializer
		: undefined;
}

async function eventsOf(
	events: Symbol,
	listeners: readonly Listener[],
	opened: Opened,
): Promise<EventReference[]> {
	const { checker } = opened;
	const references: EventReference[] = [];
	for (const property of await checker.getPropertiesOfType(await checker.getTypeOfSymbol(events))) {
		const value = await checker.getTypeOfSymbol(property);
		if (!isStringLiteralType(value)) {
			throw new Error(`${EVENTS}.${property.name} is not a string literal`);
		}
		const pattern = new RegExp(`\\b${EVENTS}\\.${property.name}\\b`);
		const listener = listeners.find(({ initializer }) => pattern.test(initializer.getText()));
		const handler =
			listener !== undefined && isArrowFunction(listener.initializer)
				? listener.initializer.parameters[0]?.type
				: undefined;
		const payload =
			handler !== undefined && isFunctionTypeNode(handler)
				? handler.parameters[0]?.type
				: undefined;
		if (listener === undefined || payload === undefined) {
			throw new Error(
				`${EVENTS}.${property.name}: no exported listener \`(handler: (payload: T) => void)\` names it`,
			);
		}
		references.push({
			name: value.value,
			constant: property.name,
			listener: listener.name,
			doc: await docOf(property, opened),
			payload: await textOf(payload, opened),
			fields: await fieldsOf(await checker.getTypeFromTypeNode(payload), opened),
		});
	}
	return references;
}

export async function apiOf(entry: string): Promise<Api> {
	await using api = new API({ cwd: ROOT, fs: LINKS_KEPT });
	const config = join(ROOT, "tsconfig.json");
	const snapshot = await api.createSnapshot({ openProjects: [config] });
	const project = snapshot.getConfiguredProject(config);
	if (project === undefined) {
		throw new Error(`${config} did not open`);
	}
	const { checker, program } = project;
	const problems = [
		...(await program.getSyntacticDiagnostics(entry)),
		...(await program.getSemanticDiagnostics(entry)),
	];
	if (problems.length > 0) {
		throw new Error(formatDiagnostics(problems, program));
	}
	const source = await program.getSourceFile(entry);
	const moduleSymbol = source === undefined ? undefined : await checker.getSymbolAtLocation(source);
	if (moduleSymbol === undefined) {
		throw new Error(`${entry} is not a module`);
	}
	const opened: Opened = { api, checker };
	const reference: Api = { functions: [], constants: [], types: [], events: [] };
	const listeners: Listener[] = [];
	let events: Symbol | undefined;
	for (const exported of await checker.getExportsOfModule(moduleSymbol)) {
		const symbol =
			exported.flags & SymbolFlags.Alias ? await checker.getAliasedSymbol(exported) : exported;
		const name = exported.name;
		if (name === "default") {
			continue;
		}
		if (symbol.flags & (SymbolFlags.Interface | SymbolFlags.TypeAlias)) {
			reference.types.push(await typeOf(symbol, opened));
			continue;
		}
		const [signature] = await checker.getSignaturesOfType(
			await checker.getTypeOfSymbol(symbol),
			SignatureKind.Call,
		);
		const initializer = await initializerOf(symbol);
		const isFunction =
			initializer !== undefined &&
			(isArrowFunction(initializer) || isFunctionExpression(initializer));
		if ((symbol.flags & SymbolFlags.Function || isFunction) && signature !== undefined) {
			reference.functions.push(await functionOf(name, symbol, signature, opened));
			if (initializer !== undefined) {
				listeners.push({ name: symbol.name, initializer });
			}
		} else if (symbol.flags & SymbolFlags.Variable) {
			if (name === EVENTS) {
				events = symbol;
			}
			reference.constants.push({
				name,
				type: await typeTextOf(symbol, opened),
				doc: await docOf(symbol, opened),
			});
		}
	}
	if (events !== undefined) {
		reference.events = await eventsOf(events, listeners, opened);
	}
	return reference;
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

export async function referenceOf(root: string = ROOT): Promise<Reference> {
	const pkg = JSON.parse(readFileSync(join(root, "package.json"), "utf8")) as {
		name: string;
		version: string;
		peerDependencies?: Record<string, string>;
	};
	const cargo = Bun.TOML.parse(readFileSync(join(root, "Cargo.toml"), "utf8")) as {
		package: { name: string; "rust-version": string };
		dependencies: { tauri: { version: string } };
	};
	const api = await apiOf(join(root, "lib", "main.ts"));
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
	const reference = await referenceOf();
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
