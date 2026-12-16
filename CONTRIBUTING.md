# Contributing to tauri-plugin-wallpaper

Thanks for helping. tauri-plugin-wallpaper is a Tauri 2 plugin: a Rust crate with a small TypeScript API, on the Rust core [`as-wallpaper`](https://github.com/thembalawi/as-wallpaper).

## Setup

- Rust 1.93 or newer. On Windows, the MSVC toolchain; on Linux, Tauri's [system packages](https://v2.tauri.app/start/prerequisites/).
- Bun 1.4 or newer.
- The web engine of your system, to run the demo: WebView2, WebKitGTK or WKWebView.
- The core cloned beside this repository, at `../as-wallpaper`: the crate builds on it by path.

```sh
git clone https://github.com/thembalawi/as-wallpaper ../as-wallpaper
bun install
```

## Checks

These pass before a pull request:

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
bun run typecheck             # tsc under Bun: lib/, test/ and scripts/
bun run lint                  # Biome (tabs, 120 columns); bun run fix applies it
bun test                      # the TypeScript suite
bun run build                 # dist/: ESM and declarations
bun pm pack --destination pack && bun scripts/check-pack.ts pack/tauri-plugin-wallpaper-<version>.tgz
```

The example app and the docs samples are crates of their own, so check them too: in `examples/demo`, `bunx --bun tsc --noEmit` and `bun run build`; in `examples/demo/src-tauri` and in `examples/docs`, `cargo fmt --check` and `cargo clippy -- -D warnings`.

CI runs the same checks on each system it builds for. Run `cargo fmt --all` and `bun run fix` last.

## Demo

The demo in `examples/demo/` carries every control of the plugin, and a status line with the desktop mode and where the icons sit. From `examples/demo`, run `bun install`, then `bun run tauri`. It opens real windows and puts one behind your desktop icons.

## Rules

1. **Bun only.** Use `bun` and `bunx --bun`; never `node`, `npm` or `npx`.
2. **One command, three places.** A new command goes into `build.rs` `COMMANDS`, `permissions/default.toml` and `lib/main.ts` in the same change.
3. **Desktop behaviour lives in the core.** A change to how a window becomes or stops being a wallpaper goes to [`as-wallpaper`](https://github.com/thembalawi/as-wallpaper); this repository maps it to Tauri, with one adapter for every system. Only the window handle (`src/platform/handle.rs`) and input delivery (`src/platform/input/`) differ by system here.
4. **One support sentence.** The sentence near the top of `README.md` on which systems the plugin runs on is the maintainer's; a pull request leaves it as it is, and other docs name no system.

## Tests

- `cargo test` runs the Rust unit tests and `tests/plugin.rs` on Tauri's mock runtime.
- `test/` holds the TypeScript tests (`bun:test`), with the Tauri API mocked.
- No automatic test opens a window or changes the desktop.

## Docs

A behaviour change updates `README.md` and `TUTORIAL.md` when they mention it, and `CHANGELOG.md` when users see it.

## Commits and pull requests

One imperative line saying what and why. Keep a pull request to one change.
