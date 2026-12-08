# Host and platform support

TakeQuill separates the capture backend running on the computer from the agent
that reads the skills. A passing build is not proof that desktop capture, system
permissions, or skill discovery work on a real host.

## Platform evidence

| Platform | Planned backend | Current implementation evidence | User-facing status |
| --- | --- | --- | --- |
| Windows 11 x64 | Windows Graphics Capture / D3D11 | Not yet verified on a real desktop | Experimental; do not claim capture support until a native window and screen recording pass |
| macOS 15+ Apple Silicon | ScreenCaptureKit | Not yet verified on a real desktop | Experimental; permission and capture behavior remain unverified |
| Ubuntu 24.04 x64 Wayland/GNOME | XDG ScreenCast Portal / PipeWire | Not yet verified in a Wayland session | Experimental; portal picker and PipeWire behavior remain unverified |

CI compile and unit-test results must be recorded separately from real desktop
checks. A successful CI job alone does not move a platform to verified.

The available interactive desktop in this development environment is Windows
only. No macOS or GNOME Wayland desktop session is available for permission,
portal-picker, or recording acceptance. A release must remain blocked until
native macOS ScreenCaptureKit and Wayland portal/PipeWire acceptance is run on
those desktop sessions. Windows must also pass its native capture acceptance;
the presence of a Windows desktop alone is not evidence that the CLI backend
works.

## Agent discovery evidence

The canonical skill source is `skills/<name>/SKILL.md`. Installers or host
specific directories may be generated from this source, but must preserve the
same content. A host is verified only after the skill is discovered in a clean
project and an agent can invoke a relevant workflow using the packaged CLI.

| Host | Intended discovery path | Current evidence |
| --- | --- | --- |
| Codex | `.codex-plugin/plugin.json` and `skills/` | Manifest/workflows in progress; clean install not verified |
| Claude Code | `.claude/skills/` | Packaging not implemented or verified |
| Pi | `.agents/skills/` | Packaging not implemented or verified |
| Oh My Pi | `.omp/skills/` | Packaging not implemented or verified |
| OpenCode | `.opencode/skills/` | Packaging not implemented or verified |
| Antigravity | `.agents/skills/` | Packaging not implemented or verified |

Do not advertise support as verified until the evidence row has a reproducible
command, host version, and result. Keep version-specific install paths in sync
with each host's official documentation.
