---
name: capture-screenshot
description: Capture one user-selected application window or display to a local PNG with TakeQuill. Use when the user asks for a screenshot or screen capture.
---

# Capture a screenshot

1. Confirm the exact window or display the user explicitly selected and the destination `.png`
   path. Ask when either is unclear. Screen capture includes every visible item on that display,
   and TakeQuill does not redact screenshots.
2. Run `takequill doctor --json`. Continue only when the JSON response is successful and
   `result.platform_capture.available` is `true`. If capture is unavailable, show its message
   and stop.
3. Use exactly one source selector and a new output path:

   ```text
   takequill screenshot --window <exact-title-or-window-id> --output <new-file>.png --json
   takequill screenshot --screen [index] --output <new-file>.png --json
   ```

   On Windows and macOS, screen indexes are 1-based; omitting the index selects the primary
   display. On Wayland, omit the index to open the desktop screen picker. Wayland window capture
   uses `--window picker` to open its window picker. Do not guess a display index or imply that a
   picker can exclude sensitive items from a full-screen capture.
4. Require exit code `0`, `ok: true`, and positive `result.width` and `result.height`. Confirm
   the file exists at `result.path`. If the window closes, selection fails, permission is denied,
   or output already exists, report the error and ask for the needed correction.
5. Tell the user the saved path and dimensions. Ask them to review the image for private
   information before sharing it.
