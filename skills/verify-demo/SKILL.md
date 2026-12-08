---
name: verify-demo
description: Check a TakeQuill recording and screenplay before a demo is shared.
---

# Validate a demo

1. Run `takequill inspect RECORDING --json` and note supported container/codecs, dimensions, and duration.
2. Run `takequill validate PROJECT.json --json`; resolve source bounds, timing, mask, and audio errors it reports.
3. Render to a new temporary output and compare the cover and representative moments using `takequill preview PROJECT.json --at-ms TIME --output frame.png`.
4. Confirm the output is playable and the masks cover the intended sensitive regions at every affected frame.

Validation does not certify that private information is absent. A human must review the final video before it is shared.
