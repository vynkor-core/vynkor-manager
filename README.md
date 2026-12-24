# Vynkor manager

`vynm` installs, updates and checks plugins for the
[Vynkor kernel](https://github.com/vynkor-core/vynkor). It downloads a signed archive,
verifies it, shows what the plugin asks for, and writes the file the kernel starts it from.

[![Release](https://img.shields.io/github/v/release/vynkor-core/vynkor-manager?label=release)](https://github.com/vynkor-core/vynkor-manager/releases/latest)
[![CI](https://github.com/vynkor-core/vynkor-manager/actions/workflows/ci.yml/badge.svg)](https://github.com/vynkor-core/vynkor-manager/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT%20or%20Apache--2.0-blue)](#license)

[Plugin catalog](https://vynkor.win/marketplace) ·
[Kernel](https://github.com/vynkor-core/vynkor) ·
[Report a problem](https://github.com/vynkor-core/vynkor-manager/issues)

## Install

Together with the kernel, checked by sha256, into `~/.local/bin` (Linux x86_64, aarch64):

```bash
curl -fsSL https://vynkor.win/install.sh | bash
```

Or from source, with stable Rust and `protoc`:

```bash
cargo install --git https://github.com/vynkor-core/vynkor-manager vynkor-manager
```

## Use

```bash
vynm search weather
vynm install weather      # shows its permissions and asks; installs `network` too, which it needs
vynm verify               # has anything changed since the install?
vynm update               # one plan, one question
vynm rollback weather     # back to the previous version, with its data
```

| Command | What it does |
|---|---|
| `search`, `info`, `list`, `outdated` | look; add `--json` for scripts |
| `install <target>` | from the store, an archive (`./x.zip`, a URL) or, with `--dev`, a local build |
| `update [slug]` | newer versions only; a rebuild of the same version needs `--force` |
| `verify [slug]` | compare installed files with what was installed |
| `rollback <slug>` | the version before the last update |
| `enable`, `disable`, `remove <slug>` | start with the kernel or not; uninstall |
| `adopt <slug>…` | take plugins you put there by hand into the ledger |
| `bundle export`, `bundle import` | move plugins to a computer without internet |
| `new <name>` | start a plugin: code, tests, CI and a README |
| `keygen`, `sign`, `package` | publish your own |
| `init`, `cache clean`, `completions <shell>` | housekeeping |

`<target>` is `[<source>/]<slug>[@<version>]`. `--dry-run` prints the plan and writes nothing.

## What it checks

- The Ed25519 signature of every store plugin, its sha256, whether the version was
  withdrawn, and whether your kernel is new enough. A mismatch stops the install.
- An archive from a path or a URL has no store signature: you vouch for it.
- Permissions are shown before anything is written. Plugins that a plugin needs are
  installed too, each with its own question.
- A plugin starts in the kernel's sandbox. It gets a network only if it has the network
  permission and opens connections itself.

`vynm` never overwrites a file in `plugins.d/` that already exists, so your settings survive
updates.

## Files

| Path | Holds |
|---|---|
| `~/.config/vyn/config.yaml` | plugin sources, shared with the kernel; `vynm init` creates it |
| `~/.config/vyn/plugins.d/<slug>.yaml` | how the kernel starts the plugin |
| `~/.local/lib/vyn/plugins/<slug>/` | the plugin |
| `~/.local/share/vyn/installed.json` | what was installed, from where, with which checksum |

`VYNM_PLUGIN_DIR`, `VYNM_STATE_DIR` and `VYNM_DATA_DIR` move them.

An update also copies the plugin's data, and `rollback` puts it back, so an old version
never reads data that a new one converted. The copy is taken while the kernel runs: update a
plugin when it is idle.

## Exit codes

Stable, for scripts:

| Code | Meaning |
|---|---|
| `0` | success |
| `1` | bad input, missing plugin, invalid manifest and other failures |
| `2` | network error |
| `3` | verification failed: signature, checksum, withdrawn version, damaged archive, changed files |

## Plugin ids

Up to 32 ASCII letters, digits, `.`, `-` and `_`; not `kernel`. The kernel has the same rule.

## Develop

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

`vynm` does not depend on the kernel: both use
[`vynkor-wire`](https://github.com/vynkor-core/vynkor-wire) for manifests, and meet only in the
files above. [docs/history](docs/history) keeps the notes from building it. Releases:
[RELEASING.md](https://github.com/vynkor-core/vynkor/blob/develop/docs/RELEASING.md).

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
