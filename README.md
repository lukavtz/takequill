# TakeQuill

TakeQuill is an original, local-first toolkit for capturing and preparing short
product demos. This repository is in active development; use the [CLI
reference](docs/cli.md) for implemented commands and the [support
matrix](docs/host-support.md) for evidence and known gaps.

## Current CLI

The current CLI provides:

- `doctor`, `inspect`, and `validate` for prerequisites, local media metadata,
  and project checks.
- `preview` and `render` for project-based frame composition and VP9 WebM
  output, with optional Opus audio.
- `screenshot` and `record` for experimental desktop capture. Windows, macOS,
  and Wayland adapters are in the source; native support is not verified on all
  platforms. Wayland window capture uses the portal picker.

FFmpeg and ffprobe are external requirements. See the [CLI reference](docs/cli.md)
for accepted project schema, inputs, flags, and outputs.

## Agent workflows

The canonical agent skills live in [`skills/`](skills/). They provide setup,
demo planning, editing, and validation guidance. Codex marketplace metadata is
at `.agents/plugins/marketplace.json`, and the plugin manifest is at
`.codex-plugin/plugin.json`. See [agent installation](docs/agent-install.md)
for project-local packaging, [host evidence](docs/host-support.md) for the
discovery matrix, and [workflow coverage](docs/capture-workflows.md) for
implemented and future flows.

## Development

The Rust MSRV and CI toolchain are 1.87.0. FFmpeg and ffprobe are installed
separately, not bundled. Follow [development setup](docs/development.md) to
run checks locally. Cross-platform CI and real desktop capture acceptance are
tracked separately.

## Platform status

Windows 11 x64, macOS 15+ Apple Silicon, and Ubuntu 24.04 x64 Wayland/GNOME are
the target environments. A build or test pass does not establish native
permissions or capture behavior. See the [support matrix](docs/host-support.md)
for tested versions, CI results, desktop acceptance, and release gates.

## License

Original TakeQuill work is licensed under MIT. Dependency and asset notices are
tracked in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md); the project does
not claim those components are MIT licensed.
