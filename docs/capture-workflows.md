# Capture workflow coverage

[Русская версия](ru/capture-workflows.md)

TakeQuill is original software for local capture, editing, validation, and
rendering. The CLI includes local media commands and experimental desktop
`screenshot` and `record` commands. See the [CLI reference](cli.md) and
[host evidence](host-support.md) before relying on any platform capture path.

| Workflow | TakeQuill path | Current status |
| --- | --- | --- |
| Record a desktop demo | `record-demo` skill and `takequill record --window NAME --duration-ms N --output VIDEO.webm` or `--screen [INDEX]` | Command and platform adapters are implemented. The skill requires an explicit source and warns that captures have no redaction or audio. Windows generated-window resize acceptance is still failing; macOS and Wayland native acceptance is unavailable here. |
| Capture a screenshot | `capture-screenshot` skill and `takequill screenshot --window NAME --output FRAME.png` or `--screen [INDEX]` | Command and platform adapters are implemented. The skill requires an explicit source and warns that captures have no redaction. See the per-platform build and desktop evidence. |
| Plan a demo | `plan-demo` skill | Produces a written shot list; it does not capture. |
| Edit and render a recording | `edit-demo-video` skill and `takequill preview` / `takequill render` | CLI supports project-based previews and VP9 WebM renders, with optional Opus audio. |
| Validate a recording | `verify-demo` skill and `takequill inspect` / `takequill validate` | Checks local media metadata and project structure, source bounds, and optional audio. |
| Check an automatic capture preference | No TakeQuill command | No preference store. |
| Offer a demo after a PR | No TakeQuill command | No PR watcher or automatic prompt. |
| Publish a demo on a PR/MR | No TakeQuill command | No built-in upload. Future publication requires user confirmation. |
| Set up the tool | `takequill-setup` skill | Provides setup instructions. Clean-project host checks are partial and listed in the host evidence matrix. |

TakeQuill does not monitor PRs, read another product's capture settings, or
publish videos automatically. Keep skills synchronized with commands that are
actually implemented, and keep capability claims separate from native host
acceptance.
