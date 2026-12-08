# Host and platform support

TakeQuill separates the capture backend running on the computer from the agent
that reads the skills. A passing build is not proof that desktop capture, system
permissions, or skill discovery work on a real host.

## Platform evidence

| Platform | Planned backend | Current implementation evidence | User-facing status |
| --- | --- | --- | --- |
| Windows 11 x64 | Windows Graphics Capture / D3D11 | At `0e29132542a4952735cf1a04024bf6576f9f1ae4`, Windows CI job passed FFmpeg/codec preflight, format, Clippy, build, and Rust tests in [run 48084503142](https://github.com/lukavtz/takequill/actions/runs/48084503142). The generated-window smoke script covers screenshot, 10-second recording, resize, close, and duplicate-title cases; the resize acceptance is still failing locally. | Experimental; CI is not native desktop acceptance. Capture remains unverified. |
| macOS 15+ Apple Silicon | ScreenCaptureKit | Code is present; the macOS 15 CI job for SHA `0e29132542a4952735cf1a04024bf6576f9f1ae4` was queued when recorded. No native permission or recording acceptance. | Experimental; build and native capture are not yet verified. |
| Ubuntu 24.04 x64 Wayland/GNOME | XDG ScreenCast Portal / PipeWire | At SHA `0e29132542a4952735cf1a04024bf6576f9f1ae4`, Linux preflight and format passed; Clippy failed on two Linux adapter lints. Fixes are in the next local change and need a CI rerun. No Wayland session is available. | Experimental; compile and portal/PipeWire behavior remain unverified. |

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
| Codex | `.codex-plugin/plugin.json`, local marketplace, and `.agents/skills/` | Codex 0.174.0: temporary `CODEX_HOME` marketplace add/list/install succeeded; installed skills matched the canonical collection. In a clean project, setup and screenshot skills were discovered and read; the setup skill ran `takequill doctor --json`, which found media prerequisites and reported Windows capture unavailable `0x80070424`. No capture was executed. GitHub shorthand install is unverified. |
| Claude Code | `.claude/skills/` | Claude Code 2.1.339 is installed, but the isolated profile had no credentials; clean-project agent execution was not verified. |
| Pi | `.agents/skills/` | Not installed on this machine; discovery and execution unverified. |
| Oh My Pi | `.omp/skills/` | OMP 19.4.9 is installed, but no default model or API key was configured; clean-project execution was not verified. |
| OpenCode | `.opencode/skills/` | OpenCode 2.4.4 is installed, but no authenticated integrations were configured; clean-project execution was not verified. |
| Antigravity | `.agents/skills/` | Not installed on this machine; discovery and execution unverified. |

Do not advertise support as verified until the evidence row has a reproducible
command, host version, and result. Keep version-specific install paths in sync
with each host's official documentation.
