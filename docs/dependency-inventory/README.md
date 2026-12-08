# Locked Rust dependency inventory

Русская версия: [инвентаризация зависимостей Rust](../ru/dependency-inventory.md).

The JSON files in this directory are generated from `Cargo.lock` and Cargo's
target-filtered resolved dependency graph:

```sh
python scripts/generate_dependency_inventory.py
python scripts/generate_dependency_inventory.py --check
```

Each target file lists resolved release dependencies by crate name, version,
Cargo SPDX license expression, source, and the paths and SHA-256 digests of
license-like files found beside each crate's `Cargo.toml`. Development-only
dependencies are excluded. The inventories cover these shipped build targets:

- `x86_64-pc-windows-msvc`
- `aarch64-apple-darwin`
- `x86_64-unknown-linux-gnu`

These records make the locked graph reproducible. They do not copy the license
texts into the application package, determine which files must ship, or replace
a review of license expressions, notices, attribution, bundled assets, and
external FFmpeg/ffprobe obligations. Binary redistribution remains blocked
until that separate license-text and packaging audit is complete.
