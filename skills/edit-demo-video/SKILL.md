---
name: edit-demo-video
description: Assemble a local TakeQuill demo from an existing recording and screenplay.
---

# Create a demo video

1. Use a recording selected by the user. Run `takequill inspect INPUT --json` and resolve unsupported codecs before editing.
2. Draft a project JSON using the documented project schema and only include clips, zoom, captions, masks, and optional imported audio requested by the user.
3. Run `takequill validate PROJECT.json --json` and resolve every reported error.
4. Render to a new destination with `takequill render PROJECT.json --output demo.webm`. Do not overwrite an existing file.
5. Render representative frames with `takequill preview PROJECT.json --at-ms TIME --output preview.png` and review them before sharing locally.

Keep the source and output local. This workflow does not post to a PR or external service.
