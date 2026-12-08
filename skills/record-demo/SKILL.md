---
name: record-demo
description: Record a user-approved application window or display to a local VP9 WebM with TakeQuill. Use when the user asks to record a demo, screen, or visible issue.
---

# Record a demo

1. Confirm the exact window or display the user explicitly selected, the requested duration,
   and a new `.webm` destination path. Ask when any of these are unclear. Recording captures
   visible content without audio or redaction; have the user close private windows and remove
   secrets from view before starting.
2. Run `takequill doctor --json`. Continue only when the JSON response is successful,
   `result.platform_capture.available` is `true`, `result.ffmpeg.available` and
   `result.ffprobe.available` are `true`, and `result.encoders.vp9_libvpx` is `true`. If a
   prerequisite is unavailable, report the failed check and its diagnostic details, then stop.
3. Use exactly one source selector and the duration in integer milliseconds:

   ```text
   takequill record --window <exact-title-or-window-id> --duration-ms <milliseconds> --output <new-file>.webm --json
   takequill record --screen [index] --duration-ms <milliseconds> --output <new-file>.webm --json
   ```

   On Windows and macOS, screen indexes are 1-based; omitting the index selects the primary
   display. On Wayland, omit the index to open the desktop screen picker. Wayland window capture
   uses `--window picker` to open its window picker. If the user wants to stop early, send Ctrl+C
   to the recording process. Relay the `record_ready` stderr line before reporting that capture
   has started. For long clips, pass along `record_progress` updates as they arrive.
4. Require exit code `0`, `ok: true`, a positive `result.frames` value, and a file at
   `result.path`. Report `result.stop_reason` accurately: `duration_reached` means capture ran
   until the requested wall-clock stop time, not that the output necessarily contains the full
   requested media duration. If encoding falls behind, `result.frames` and `result.duration_ms`
   can be shorter. `user_stopped`, `source_closed`, or `source_resized` means capture ended early;
   never describe an early stop as a complete recording.
5. Run `takequill inspect <result.path> --json` and report the actual output duration and media
   metadata. Ask the user to review the video for private information before sharing it.
