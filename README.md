# vynkor-manager

[![crates.io](https://img.shields.io/crates/v/vynkor-manager.svg)](https://crates.io/crates/vynkor-manager)
[![CI](https://github.com/vynkor-core/vynkor-manager/actions/workflows/ci.yml/badge.svg)](https://github.com/vynkor-core/vynkor-manager/actions/workflows/ci.yml)

Plugin marketplace manager for [vynkor](https://github.com/vynkor-core/vynkor).
The binary is **`vynm`**: it installs, updates, and manages kernel plugins from
registries.

## Install

```bash
# prebuilt static binary (Linux x86_64/aarch64) together with the kernel,
# sha256-verified, into ~/.local/bin:
curl -fsSL https://github.com/vynkor-core/vynkor/releases/latest/download/install.sh | bash

# or from source (needs protoc):
cargo install --git https://github.com/vynkor-core/vynkor-manager vynkor-manager
```

Releases are tag-driven (`git tag vX.Y.Z`, see `.github/workflows/release.yml`)
and ship `vynm-<target>.tar.gz` + `SHA256SUMS` with a build-provenance
attestation.

On first use vynm creates `~/.config/vyn/config.yaml` with the official
plugin registry pre-filled and every field documented inline — that file is
the single place where download sources live; edit it to repoint or add
sources. `vynm init [--force]` writes/regenerates the same starter config on
demand.

## What's inside

- `state` — `installed.json` ledger (`~/.local/share/vyn/` or
  `$VYNM_STATE_DIR`): one record per installed plugin with version, sha256,
  origin source, tree digest, and the version an install replaced (rollback).
  Older ledgers read back with per-field defaults, never errors.
- `dropin` — per-plugin auto-spawn drop-ins for the kernel
  (`<plugins.d>/<slug>.yaml`): write via `create_new` (O_EXCL — never follows
  a planted symlink), remove, disable/enable by rename (`.yaml.disabled`), and
  uninstall (dir + ledger record). Non-linux targets omit the `sandbox:` key,
  which only the linux kernel honors.
- `validate` — shared slug/plugin-id shape gate: non-empty ASCII
  `[A-Za-z0-9._-]`, bounded length, no bare path components.
- `package` — turn a built plugin directory into the distribution artifacts:
  release zip + `-src.zip`, `checksum.sha256`, Ed25519 `signature.sig`, the
  `dist/<slug>/versions/<version>/` layout, `latest.json`, and a v2
  `registry.json` upsert.
- `rollback` / `bundle` — restore the previous installed version kept by the
  last update, and move plugins between machines as one offline archive.
  An update also copies the plugin's data (`<data_dir>/plugins/<slug>` and
  its `database` namespace `<data_dir>/plugins/database/<slug>.db*`) to
  `<slug>.prev.data`; `rollback` swaps it back, so the old binary never
  reads data the new one migrated. `data_dir` comes from the kernel config
  (default `~/.local/share/vyn/data`). Update an idle plugin: the copy is
  taken while the kernel runs.

Env overrides follow the manager namespace: `VYNM_STATE_DIR`,
`VYNM_PLUGIN_DIR`, `VYNM_DATA_DIR`.

## Dependency direction

`vynkor-manager` never depends on the kernel crate; both depend on
[`vynkor-wire`](https://github.com/vynkor-core/vynkor-wire) for shared types
(manifest parsing/validation included). The kernel has no runtime awareness of
vynm — drop-ins are just files.

## CLI

`vynm` manages plugins across one or more configured registry sources:

```text
vynm install <target> [--source N] [-y] [--allow-unsigned] [--dry-run]
vynm install --dev <build-dir> [-y] [--dry-run]
vynm search <query> [--source N] [--json]
vynm info <target> [--source N] [--json]
vynm list [--source N] [--json]
vynm outdated [--json]
vynm update [slug] [--force] [-y] [--dry-run]
vynm verify [slug]
vynm adopt <slug>... [--force]
vynm rollback <slug>
vynm remove|enable|disable <slug>
vynm bundle export [slugs...] [--out F] [--force]
vynm bundle import <archive> [--force]
vynm cache clean
vynm keygen|sign|new          # maintainer tooling
vynm package <dir> --name N --description D [--key F] ...   # see --help
vynm completions <bash|zsh|fish>
```

`<target>` is `[<source>/]<slug>[@<version>]`. Archives bypass registries:
a path (`./x.zip`) or direct URL installs without a signature/sha256-channel
guarantee. `--dry-run` resolves and prints the plan (permissions included)
but writes nothing. `bundle` moves installed plugins to air-gapped machines;
import verifies every tree digest against the bundled ledger before
committing anything.

`adopt` takes plugins you put in the plugin dir by hand (a local build, a
copied tree) into the ledger as `dev` installs: `verify` reports them as
`DEV` (or `DEV (changed since adopt)`) instead of `TAMPERED`, and `update`
never replaces them. Re-run it after a rebuild to re-baseline; `--force`
re-records a store install whose tree you rebuilt. `vynm install <slug>`
over a dev install hands it back to the store.

`install --dev <dir>` installs a local build (a dir with `plugin.json` and
the built binary, the layout `vynm package` takes) through the same pipeline
as an archive install: manifest check, permission prompt, swap with the
previous tree kept for `rollback`, drop-in config. The ledger records it as
`dev` with the build dir as its source, so `verify` shows `DEV` and `update`
skips it. Only the files the manifest lists (or the binary and
`plugin.json`) are copied.

Plugin ids follow the kernel's registration rule everywhere `vynm` takes
one (`new`, `package`, and `plugin.json` on `install`): at most 32 bytes
(the frame target width), ASCII letters, digits, `.`, `-`, `_`, and not
`kernel`.

### Starting a plugin

`vynm new <name>` scaffolds a Rust plugin: `plugin.json`, `Cargo.toml`
(published `vynkor-sdk`), `src/main.rs` with one `hello` action and its unit
tests, a GitHub Actions workflow (fmt, clippy, test, release build), and a
README with the local-install and `vynm package` steps.

### Exit codes — scripting contract

The mapping is type-based, not message-based: security refusals carry the
`Verification` error class internally. This table is stable API for scripts:

| Code | Meaning |
|---|---|
| `0` | success |
| `1` | generic failure (bad input, missing plugin, manifest invalid, …) |
| `2` | network error (registry fetch/download failed) |
| `3` | verification failure — signature mismatch, digest mismatch,
  revoked entry, malformed/zip-slip archive, tampered tree |

### Shell completion

Static scripts: `vynm completions bash > …` (likewise `zsh`, `fish`).
Dynamic slug completion is exposed as the hidden command `__complete-slugs`,
which serves the LOCAL registry caches first (instant, offline) and only
touches the network when no usable cache exists.

## Gates

Same as every vynkor repo: `cargo test`, `cargo clippy --all-targets -- -D
warnings`, `cargo fmt --check`.

## License

MIT
