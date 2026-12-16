---
name: tauri-plugin-wallpaper-release
description: Prepare a tauri-plugin-wallpaper release. Use when the owner asks to publish, release, ship or cut a version, bump the version, write the changelog entry for a version, or asks how a release reaches crates.io and npm. It covers the version bump and changelog commit, the precondition on the core, the release workflow, and the trusted publishers. It never publishes by itself.
---

# Releasing tauri-plugin-wallpaper

A release is one commit on `main` that sets one version in `Cargo.toml` and `package.json` (with `Cargo.lock` following) and adds the matching section to `CHANGELOG.md`. The release workflow does the rest after the owner's approval clicks, one per registry. Never publish, tag, push or run `gh workflow run` unless the owner asks for exactly that.

## Decide

- A user-visible change (behaviour, commands, events, the Rust or TypeScript API, a fix) needs a new version. Docs, CI, tests and refactors do not: merge them without a bump and the workflow skips with no approval request.
- SemVer at 5.x: a breaking change bumps the major, a feature the minor, a fix the patch.
- The crate and the npm package always share one version, even when only one side changed. Why: the workflow refuses a commit where they differ, and users match the two by number.

## Before the first 5.x release

`as-wallpaper` must be on crates.io first, released from its own repository and tagged `v<core version>` there. Its dependency in `Cargo.toml` carries that exact version beside `path` (`as-wallpaper = { version = "1.0.0", path = "../as-wallpaper" }`); raise it with each core release the plugin needs. Why: `cargo package` refuses a path dependency without a version, crates.io resolves the published crate's dependency by that version, and the workflow checks the core out at that tag.

## Prepare the commit

1. Run the verify commands from `CLAUDE.md` until every one is green.
2. Run `bun run build`, then `bun pm pack --destination pack`, then `bun scripts/check-pack.ts pack/tauri-plugin-wallpaper-<version>.tgz`. The tarball holds `package.json`, `README.md`, `LICENSE`, `dist/` (`main.js`, `main.d.ts`, `reference.json`) and `skills/tauri-plugin-wallpaper/` (`SKILL.md`, `references/`) only, no `.map` file. Run `cargo package --list` and read it: `Cargo.toml`, `Cargo.toml.orig`, `.cargo_vcs_info.json`, `Cargo.lock`, `README.md`, `LICENSE`, `build.rs`, `src/` and `permissions/` only. The workflow enforces the same.
3. In one commit:
   - Set `version` in `Cargo.toml` and `package.json`; `cargo check` updates `Cargo.lock` to match.
   - Add the section to `CHANGELOG.md` directly under the intro: `## <version> - <YYYY-MM-DD>` and one bullet per user-visible change, written for users. Why: the workflow cuts this section out by its exact heading and uses it as the GitHub Release notes. Never write `## v<version>` or a link in the heading.
   - Update `README.md` and `TUTORIAL.md` if behaviour changed.
4. `dist/`, `target/`, `pack/` and any `.tgz` stay out of the commit (all ignored).

## What the workflow does

`.github/workflows/release.yml` runs on a push to `main` that changes `Cargo.toml`, `package.json` or the workflow, and on manual dispatch.

- `version`: reads `Cargo.toml` with `cargo metadata` and checks both names, that `Cargo.toml` and `package.json` carry one version, that the core dependency names an exact `x.y.z` (its `core` output), and compares it with crates.io, npm and the GitHub Releases. A version on both registries stops here with no approval asked. It fails when an unpublished version is not newer than a registry's latest.
- `build`: Windows, with the core checked out beside the repo at its tag `v<core version>`, on the Rust version pinned as `RUST_TOOLCHAIN` in the workflow (the declared `rust-version`; rustfmt runs on stable). The changelog gate, the same checks as CI, `cargo package --locked` (which builds the packaged crate against the core from crates.io), `bun pm pack`, check-pack on the tarball. It passes the commit, the core's commit, the tarball's sha256 and the sha256 of the crate's file list as job outputs; the `.crate` sha256 goes to the job summary only. No publish identity exists in this job.
- `check`: CI's Rust checks on Linux (`ubuntu-24.04`: Tauri's prerequisite packages, clippy, `cargo test`, and the `gtk::lab` input test under `xvfb-run` at `GDK_SCALE` 1 and 2) and macOS (`cargo check`, clippy, `cargo test`), on the same pinned Rust version, with the core beside the repo at the same tag. It packages nothing: the crate and the tarball are the same files on every runner. Both publish jobs wait for `build` and `check`.
- `publish-npm`: environment `npm`, which waits for the owner's approval. Checks the pinned npm and the tarball's sha256, then `npm publish --access public --provenance` under the job's OIDC identity. No checkout and no install.
- `publish-crate`: environment `crates-io`, which waits for the owner's approval. Checks out the same commit and core commit, installs the pinned Rust version, compares the crate's file list with build's, then `cargo publish --locked --no-verify` with a short-lived token from `rust-lang/crates-io-auth-action`. Nothing is compiled while the token exists.
- Each publish job skips a version its registry already has, so a re-run is safe.
- `release`: runs only when each publish job succeeded or was skipped because its registry had the version. Tags `v<version>` at this run's commit, or at the commit the npm provenance names for a version published earlier, with notes cut from the changelog section. An existing Release is left alone.

Why `npm` appears only in `publish-npm`: `bun publish` cannot exchange OIDC for a token or attach provenance.

## Trusted publishers (owner's hand, once)

The owner adds both trusted publishers only when the release is about to run: npm stages a new entry and drops it unused after 2 days (crates.io documents no expiry). Run the release workflow right after adding them; no patch release is made only to prove them.

1. crates.io, `tauri-plugin-wallpaper`, Settings, Trusted Publishing: GitHub, owner `thembalawi`, repository `tauri-plugin-wallpaper`, workflow `release.yml`, environment `crates-io`.
2. npmjs.com, `tauri-plugin-wallpaper`, Settings, Trusted publishing: GitHub Actions, user `thembalawi`, repository `tauri-plugin-wallpaper`, workflow `release.yml`, environment `npm`, with npm publish allowed.
3. In the GitHub repository, environments `crates-io` and `npm` on `main`, the owner as required reviewer.
4. After the first release through the workflow, the owner disallows tokens: on npmjs.com "Require two-factor authentication and disallow tokens"; on crates.io, trusted publishing only where the crate's settings offer it, and he revokes every API token that could publish the crate.

## Check afterwards

- `gh run list --workflow release.yml` and `gh run view <id>` show the run; the owner approves the `crates-io` and `npm` environments in GitHub.
- `bun info tauri-plugin-wallpaper version` reads npm; `cargo info tauri-plugin-wallpaper` reads crates.io.
- An OIDC or authentication error in a publish job points at that registry's trusted publisher settings. Only the owner can change them.
