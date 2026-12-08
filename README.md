<p align="center">
  <img src="assets/takequill-icon.svg" width="52" alt="TakeQuill icon: a quill inside a capture frame">
</p>

<h1 align="center">TakeQuill</h1>

<p align="center">
  Capture a window, shape a timeline, and render a shareable WebM from one local project.
  <br>
  <a href="#build-from-source">Build</a> · <a href="docs/cli.md">CLI guide</a> · <a href="docs/host-support.md">Platform evidence</a> · <a href="README.md">EN</a> · <a href="README.ru.md">RU</a>
</p>

**Windows smoke check:** 706 × 412 screenshot; 300 frames in a 10-second VP9 WebM; close and resize stop handling verified. Capture is experimental; this covers a generated window only.

TakeQuill validates a local project, previews a frame, and renders VP9 WebM, with optional Opus audio.

## Build from source

Install [Rust](https://www.rust-lang.org/tools/install) and [FFmpeg](https://ffmpeg.org/download.html) with `ffprobe`, VP9 (`libvpx-vp9`), and Opus (`libopus`) support. Linux builds also need PipeWire development headers; see [development setup](docs/development.md).

```sh
git clone https://github.com/lukavtz/takequill.git
cd takequill
rustup toolchain install 1.87.0 --profile minimal
cargo +1.87.0 build --release --locked
cargo +1.87.0 run --release --locked -- doctor --json
```

`doctor` reports which media tools and capture backend are available on this host. To create a rendered demo, start with the [CLI guide](docs/cli.md) and its [project schema](schema/project-v1.schema.json).

## What you can do

- **Inspect and validate** local media and project files.
- **Preview and render** project timelines as VP9 WebM, with optional Opus audio.
- **Capture** a screenshot or a 30 fps recording from a selected window or display. These commands do not record audio or redact sensitive pixels.
- **Use agent workflows** for setup, demo planning, editing, capture, and verification. The canonical skills and host packaging are in [`skills/`](skills/).

See the [command reference](docs/cli.md), [workflow map](docs/capture-workflows.md), and [agent setup guide](docs/agent-install.md).

## Workflow

<p align="center">
  <img src="assets/readme/film-timeline-en.svg" width="100%" alt="TakeQuill workflow: capture a screen, arrange and annotate clips in a local project, then render a WebM video">
</p>

After `doctor` confirms capture is available, capture a window by its exact title:

```sh
cargo +1.87.0 run --release --locked -- screenshot --window "Window title" --output ./shot.png --json
```

Replace `Window title` with the title shown by your desktop. On Wayland, use the portal picker as described in the [CLI guide](docs/cli.md). Review the window before capture: TakeQuill does not redact sensitive content.

## Platform status

Capture adapters target Windows 11, macOS 15+ on Apple Silicon, and Ubuntu 24.04 with GNOME Wayland. CI has passed on Windows and Apple Silicon macOS in the [current main run](https://github.com/lukavtz/takequill/actions/runs/48105223443), and on Windows and Ubuntu for the same source revision in [PR checks](https://github.com/lukavtz/takequill/actions/runs/48089473165). CI covers builds and tests, not desktop permissions or native capture. The Windows check above covers only a generated window; macOS and Wayland capture have not been verified. Treat capture as experimental and check the [evidence and limitations](docs/host-support.md) before relying on a host.

## Project status

TakeQuill is in active development. Source builds are available, but binary release packages are not published. FFmpeg and ffprobe are installed separately. See [release packaging and gates](docs/release-packaging.md) for what remains before a binary release.

## License

Original TakeQuill work is licensed under [MIT](LICENSE). Third-party software and asset notices are listed in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
