# Third-party notices

Русская версия: [уведомления о сторонних компонентах](docs/ru/third-party-notices.md).

TakeQuill's original source and documentation are licensed under MIT by the
repository's `LICENSE`. That license does not relicense dependencies or assets.

The Rust application uses `fontdue` 0.9.5 (MIT OR Apache-2.0 OR Zlib),
`serde`, `serde_json`, `image` with PNG support, `tempfile`, `ctrlc`, and
`tokio`. Linux builds also use `ashpd` and `pipewire`; Windows builds use
`windows-rs`. Target-filtered resolved package versions, SPDX expressions, and
hashes of source license files are recorded under
[`docs/dependency-inventory/`](docs/dependency-inventory/). Regenerate or check
them with `scripts/generate_dependency_inventory.py` after dependency changes.
This inventory does not include license texts in distributable packages or
replace a complete license and attribution audit. Binary redistribution remains
blocked until that audit is finished.

The application bundles Noto Sans as a font asset:

- `assets/fonts/NotoSans-VF.ttf`: Noto Project Authors, SIL Open Font License
  1.1. The accompanying license is `assets/fonts/OFL.txt`.
- Source: `google/fonts`, tree commit
  `1179807583d55291a13604e30b6affd988d08bb4`; Git blob
  `75575046c015ff623a848096a15779867ba71453`; SHA-256
  `bfb7bb691513f12e734dc346c03a03f784912432d7e3fa8e56efcf906fe86b3d`.

FFmpeg and ffprobe are external programs in the initial development setup; they
are not included in this repository's binaries. If packages later bundle media
libraries or other assets, this file and the shipped package notices must name
each component, preserve its applicable notices, and identify its license. A
build or release must fail if required notices are missing.

No Cirro source tree, binaries, assets, or Capture skill text are included in
this project. The implementation and skill instructions are being written as
original work from the approved behavioral requirements and public platform
documentation.

`assets/takequill-icon.svg` is original TakeQuill project artwork and is
licensed under the repository's MIT `LICENSE`.
