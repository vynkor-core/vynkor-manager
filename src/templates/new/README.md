# {{name}}

A vynkor plugin scaffolded by [`vynm new`](https://github.com/vynkor-core/vynkor-manager).

## Build and test

```bash
cargo test
cargo build --release
```

`plugin.json` declares what the kernel and `vynm` read at install time
(permissions, actions, the files to extract); keep its `actions` in step with
`manifest()` in `src/main.rs` (a test checks this). CI runs the same checks
(`.github/workflows/ci.yml`).

## Try it on your kernel

```bash
mkdir -p pkg && cp plugin.json target/release/{{name}} pkg/
(cd pkg && zip -q ../{{name}}.zip plugin.json {{name}})
vynm install ./{{name}}.zip   # writes plugins.d/{{name}}.yaml
vyn restart                   # the kernel spawns installed plugins at start
```

## Publish

```bash
vynm keygen <keyname>          # once; keep the key file private
vynm package pkg --name "{{name}}" --description "<one line>" --key <keyname>.key
```

`vynm package` writes the archive, checksum and signature under `dist/` and
upserts the entry in `registry.json`.
