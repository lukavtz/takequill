# Host and platform support

[Русская версия](ru/host-support.md)

TakeQuill separates the capture backend running on the computer from the agent
that reads the skills. A passing build is not proof that desktop capture, system
permissions, or skill discovery work on a real host.

## Platform evidence

| Platform | Planned backend | Current implementation evidence | User-facing status |
| --- | --- | --- | --- |
| Windows 11 x64 | Windows Graphics Capture / D3D11 | At SHA `984ede253744d61f128f6fff8fa8325f4710622c`, Windows CI passed in [run 48105223443](https://github.com/lukavtz/takequill/actions/runs/48105223443). A clean-clone optimized generated-window check passed: screenshot 706×412; a 10-second VP9 recording produced 300 frames; close and resize returned `source_closed` and `source_resized`. An earlier optimized build, before the alpha-flatten fix, completed a 10-minute stress run: 18,000 encoded frames over 600.000 seconds, monotonic packet timestamps, full decode, and output finalization. Harness cleanup stalled; its processes were manually stopped. This does not establish long-duration behavior for the final binary or monitor capture. | Experimental; window capture has a passing smoke check. General screen capture and release readiness are unverified. |
| macOS 15+ Apple Silicon | ScreenCaptureKit | At SHA `984ede253744d61f128f6fff8fa8325f4710622c`, the macOS 26 CI job passed format, Clippy, build, and Rust tests in [run 48105223443](https://github.com/lukavtz/takequill/actions/runs/48105223443), with the macOS 15 deployment floor. This is native CI build/test evidence; real desktop permissions and recording acceptance remain unverified. | Experimental; native desktop permissions and capture behavior remain unverified. |
| Ubuntu 24.04 x64 Wayland/GNOME | XDG ScreenCast Portal / PipeWire | At SHA `984ede253744d61f128f6fff8fa8325f4710622c`, Ubuntu CI passed preflight, format, Clippy, build, and Rust tests in [run 48089473165](https://github.com/lukavtz/takequill/actions/runs/48089473165). The repeated main run, [48105223443](https://github.com/lukavtz/takequill/actions/runs/48105223443), was cancelled by the documentation push before the Ubuntu job completed. The current `main` CI run [48108403900](https://github.com/lukavtz/takequill/actions/runs/48108403900) at commit `bc96f41` passed Windows, macOS, and Ubuntu jobs. No Wayland desktop session is available, so portal picker, permissions, and native capture remain untested. | Experimental; CI does not establish portal/PipeWire desktop behavior. |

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
