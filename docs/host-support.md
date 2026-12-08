# Host and platform support

TakeQuill separates the capture backend running on the computer from the agent
that reads the skills. A passing build is not proof that desktop capture, system
permissions, or skill discovery work on a real host.

## Platform evidence

| Platform | Planned backend | Current implementation evidence | User-facing status |
| --- | --- | --- | --- |
| Windows 11 x64 | Windows Graphics Capture / D3D11 | At SHA `6ab6fe580dae3f838e4df90142de6981644bfebb`, Windows CI passed preflight, format, Clippy, build, and Rust tests in [run 48085593377](https://github.com/lukavtz/takequill/actions/runs/48085593377). A local generated-window smoke on the pending core worktree passed screenshot (706×412), 10-second VP9 record (300 frames; 10.000 seconds), resize detection (`source_resized`), close detection (`source_closed`), and duplicate-title rejection. Bounds changed from 720×420 to 900×520. The 10-minute stress run is still in progress; monitor capture has not been tested. | Experimental; this verifies the window smoke only. Do not claim general screen capture or release readiness. |
| macOS 15+ Apple Silicon | ScreenCaptureKit | On the current Windows worktree, PowerShell `$env:DOCS_RS='1'` followed by `cargo +stable check --locked --all-targets --target aarch64-apple-darwin` passed with rustc/cargo 1.100.0. This skips native Swift/Xcode linking and graphics. The macOS 15 GitHub-hosted job at SHA `6ab6fe580dae3f838e4df90142de6981644bfebb` was cancelled after 15 minutes without receiving a runner (job 147545094960 in [run 48085593377](https://github.com/lukavtz/takequill/actions/runs/48085593377)); this is a queue outcome, not a build result. CI now targets the documented `macos-26` runner while retaining the macOS 15 deployment floor. Native build, permission, and recording acceptance remain unverified. | Experimental; native build, permission, and capture behavior remain unverified. |
| Ubuntu 24.04 x64 Wayland/GNOME | XDG ScreenCast Portal / PipeWire | At SHA `6ab6fe580dae3f838e4df90142de6981644bfebb`, Ubuntu CI passed preflight, format, Clippy, build, and Rust tests in [run 48085593377](https://github.com/lukavtz/takequill/actions/runs/48085593377). No Wayland desktop session is available, so portal picker, permissions, and native capture remain untested. | Experimental; CI does not establish portal/PipeWire desktop behavior. |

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
