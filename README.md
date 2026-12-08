# TakeQuill

TakeQuill is an original, local-first toolkit for capturing and preparing short
product demos. This repository is a work in progress; the CLI and desktop
capture backends are being developed in small, reviewable increments.

The initial CLI contract is under development. The planned commands are
`doctor`, `inspect`, `validate`, `preview`, and `render`; consult
[`docs/cli.md`](docs/cli.md) before relying on command details. Desktop capture
commands and native backends are not yet available in this foundation.

## Agent workflows

The canonical agent skills live in [`skills/`](skills/). They provide setup,
demo planning, editing, and validation guidance. The Codex repository
marketplace is at `.agents/plugins/marketplace.json`; the plugin manifest is
at `.codex-plugin/plugin.json`. See [`docs/agent-install.md`](docs/agent-install.md)
for project-local packaging and [`docs/host-support.md`](docs/host-support.md)
for host discovery evidence and [`docs/capture-workflows.md`](docs/capture-workflows.md)
for workflow gaps.

## Development

Use the pinned Rust toolchain and `cargo test --locked` once the CLI foundation
is in place. FFmpeg and ffprobe are external tools; they are not currently
bundled. See [`docs/development.md`](docs/development.md) for setup details.

## Platform status

The supported desktop targets are planned as Windows 11 x64, macOS 15+ on Apple
Silicon, and Ubuntu 24.04 x64 with GNOME Wayland. Build and real desktop capture
are separate checks. No platform should be treated as capture-verified until a
native session test is recorded in [`docs/host-support.md`](docs/host-support.md).

## License

Original TakeQuill work is licensed under MIT. Dependency and asset notices are
tracked in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md); the project does
not claim those components are MIT licensed.
