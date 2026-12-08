# CLI reference

TakeQuill currently implements the commands below. The CLI is still in
development; platform and test evidence is tracked separately in
[`host-support.md`](host-support.md).

All commands accept `--json`. Success writes a versioned JSON envelope to
stdout. JSON errors use the same envelope and exit with code 2; without
`--json`, errors go to stderr. Output files must not already exist. The CLI
prints usage for an empty or unknown command; a dedicated `--help` option is
not implemented yet.

| Command | Arguments | Behavior |
| --- | --- | --- |
| `takequill doctor` | none | Reports FFmpeg, ffprobe, VP9/Opus encoders, and whether the current platform capture backend is available. |
| `takequill inspect MEDIA` | one local media file | Returns ffprobe metadata. |
| `takequill validate PROJECT.json` | one project file | Validates project structure, source duration, and optional audio stream. |
| `takequill preview PROJECT.json --at-ms N --output FRAME.png` | montage time in non-negative milliseconds | Composes one PNG frame. |
| `takequill render PROJECT.json --output VIDEO.webm` | output path | Renders VP9 WebM; if the project references audio, includes Opus audio. |
| `takequill screenshot (--window NAME \| --screen [INDEX]) --output FRAME.png` | choose one source | Captures one PNG frame; result includes `path`, `width`, and `height`. Capture does not redact sensitive content. |
| `takequill record (--window NAME \| --screen [INDEX]) --duration-ms N --output VIDEO.webm` | positive duration in milliseconds; choose one source | Records at 30 fps to VP9 WebM with no audio capture; result includes `frames`, `source_frames`, `duration_ms`, and `stop_reason`. Capture does not redact sensitive content. |

Examples:

```sh
takequill doctor --json
takequill inspect ./demo.mp4 --json
takequill validate ./demo.takequill.json --json
takequill preview ./demo.takequill.json --at-ms 2500 --output ./frame.png --json
takequill render ./demo.takequill.json --output ./demo.webm --json
takequill screenshot --window "Example App" --output ./shot.png --json
takequill record --window "Example App" --duration-ms 10000 --output ./recording.webm --json
```

Window selectors are exact window titles on Windows and macOS; a numeric window
ID disambiguates windows with the same title. On Wayland, use
`--window picker`; other selector values are rejected and do not fall back to
screen capture. Screen indices are 1-based on Windows and macOS, and an omitted
index selects the primary display. On Wayland, use `--screen` without an index
to open the portal's monitor picker; numeric monitor indices are rejected.
Check `takequill doctor --json` first and review the platform evidence before
relying on a capture path. Recording also requires FFmpeg with `libvpx-vp9`.
The current capture commands do not redact pixels; review the target window and
screen before saving or sharing any output.

Recording stops report one of `duration_reached`, `user_stopped`,
`source_closed`, or `source_resized`. Ctrl+C produces `user_stopped`; a closed
or resized target ends the video early and is reported in `stop_reason`.

## Project v1

Project files are UTF-8 JSON, at most 1 MiB, and must match
[`schema/project-v1.schema.json`](../schema/project-v1.schema.json). `source`
and optional `audio` paths are local files resolved relative to the project
file. URI schemes and UNC paths are rejected. The project needs one to 1,000
non-empty source ranges, expressed as `source_start_ms` and `source_end_ms`.
Optional effects use half-open montage-time ranges and support normalized
rectangles for zoom and mask effects plus normalized positions for captions.
Zoom scale is 1–4. Output video is limited to 16 megapixels.

Media probing is limited to local files and these FFmpeg input formats:
Matroska, WebM, MOV, MP4, AVI, MPEG, MP3, WAV, Ogg, and FLAC. Render output is
WebM with VP9; optional project audio is encoded as Opus. FFmpeg and ffprobe
must be installed separately, and render/record requires the `libvpx-vp9`
encoder. Render with project audio also requires `libopus`.

The JSON schema and command implementation are the current contract. CLI
behavior, generated-window smoke coverage, and native capture acceptance remain
under active review; passing CI alone does not establish desktop support.
