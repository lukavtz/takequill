# CLI contract (work in progress)

This reference describes the planned versioned JSON interface. Treat the
implementation as incomplete until each command lands and has contract tests.
All result-producing commands accept `--json`; progress is written to stderr.
JSON results use `{ "version": 1, "ok": true, "result": ... }` and errors
use `{ "version": 1, "ok": false, "error": { "code": ..., "message": ... } }`.

| Command | Planned use |
| --- | --- |
| `takequill doctor --json` | Report version, runtime prerequisites, and capabilities without capturing |
| `takequill inspect MEDIA --json` | Read metadata for an existing local media file |
| `takequill validate PROJECT.json --json` | Check project structure and source bounds |
| `takequill preview PROJECT.json --at-ms N --output frame.png` | Render one project frame as PNG |
| `takequill render PROJECT.json --output demo.webm` | Render a local project to VP9 WebM |

Desktop `screenshot` and `record` commands are future work and are not part of
the initial CLI contract. Do not write skills that claim these commands exist
until they are implemented and covered by platform tests.

The exact project schema, time units, no-overwrite behavior, output validation,
and media support limits must be documented alongside their implementation.
