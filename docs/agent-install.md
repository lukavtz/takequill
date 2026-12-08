# Agent skills and host installation

Русская версия: [установка навыков и среда агента](ru/agent-install.md).

TakeQuill keeps one canonical skill collection in `skills/`. The project
installer copies complete skill folders into the selected host's project-level
discovery directory. It does not write to user-wide configuration or install
the TakeQuill executable.

From a project directory, run the script from a TakeQuill checkout:

```powershell
python D:\path\to\takequill\scripts\package_agent_skills.py --host codex --project-dir .
```

Supported `--host` values and paths:

| Host | Project skill path |
| --- | --- |
| Codex | `.agents/skills/` |
| Claude Code | `.claude/skills/` |
| Pi | `.agents/skills/` |
| Oh My Pi | `.omp/skills/` |
| OpenCode | `.opencode/skills/` |
| Antigravity CLI (`agy`) | `.agents/skills/` |

The installer is safe to rerun. Identical existing files are left in place.
If an installed skill file differs from the canonical file, installation stops
before copying any files and prints every collision. Review and preserve any
local edits before resolving the collision; the installer does not overwrite
them. Unrelated files in a skill folder are preserved.

## Codex plugin marketplace

The repository includes `.agents/plugins/marketplace.json`, which exposes the
repository root's `.codex-plugin/plugin.json` plugin manifest to Codex's repo
marketplace discovery. For a public checkout, add the GitHub marketplace and
install its plugin with the Codex CLI:

```text
codex plugin marketplace add lukavtz/takequill
codex plugin add takequill@takequill
```

Codex marketplace registration and plugin installation write to the active
Codex profile. The TakeQuill packager above is project-local and has no such
profile side effects.

## Verification

Test copying and collision behavior without touching a real project:

```powershell
python -m unittest discover -s tests -p test_agent_skill_packaging.py -v
```

For host discovery, create a new empty temporary project, install skills with
the selected `--host`, and start that host from the project directory. A
successful CLI version/help command only confirms that the executable is
installed; record discovery as verified only after the agent identifies and
uses the TakeQuill skill. Keep the host version, install path, and result in
`docs/host-support.md`.

## Official host documentation

- [Codex skills and plugin packaging](https://developers.openai.com/codex/plugins/build)
- [Claude Code skills](https://code.claude.com/docs/en/skills)
- [Pi skills](https://docs.pi.dev/latest/skills)
- [Oh My Pi skills](https://github.com/can1357/oh-my-pi/blob/main/docs/skills.md)
- [OpenCode skills](https://opencode.ai/docs/skills/)
- [Antigravity agent skills](https://antigravity.google/docs/skills/)
