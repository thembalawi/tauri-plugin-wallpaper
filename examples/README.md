# tauri-plugin-wallpaper examples

- `demo/`: a Tauri app with a control window and a wallpaper window. The
  control window has the same sections as the electron-as-wallpaper demo
  (Status, Attach, Level, Input, Desktop, Visibility, Log), then "Only in
  Tauri": the wallpaper image and the occlusion monitor. The status line shows
  the desktop mode (`raised`, `classic`, `desktopType` or `desktopLevel`) and
  where the icons sit (`above`, `covered` or `absent`). When the desktop takes
  the wallpaper window and `wallpaper://lost` arrives, the demo recreates it
  and attaches it again.
- `docs/`: the samples the docs pages show, one file each, the first line its
  title (a capability's title is its `description`). `bun run typecheck`
  compiles the TypeScript ones against `lib/`, `cargo clippy` in `docs/`
  compiles the Rust one (the folder is a small Tauri app crate), and
  `scripts/reference.ts` embeds them all in `dist/reference.json`. They are
  not meant to be run.

The frontend imports the plugin from `lib/main.ts` through a Vite alias, and
`src-tauri` depends on the crate by path, so the demo always runs the current
source. From `examples/demo`, run `bun install`, then `bun run tauri`. It opens
real windows and puts one behind your desktop icons.
