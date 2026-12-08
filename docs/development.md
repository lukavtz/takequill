# Development setup

[Русская версия](ru/development.md)

CI checks the Rust 1.87.0 toolchain. Install Rust 1.87.0 with the `rustfmt` and
`clippy` components locally, then run:

```sh
rustup toolchain install 1.87.0 --profile minimal --component clippy --component rustfmt
cargo +1.87.0 fmt --all -- --check
cargo +1.87.0 clippy --locked --all-targets -- -D warnings
cargo +1.87.0 build --locked
cargo +1.87.0 test --locked
python -m unittest discover -s tests -p test_skill_distribution.py -v
python -m unittest discover -s tests -p test_agent_skill_packaging.py -v
python scripts/check-media-toolchain.py
```

The CLI is still under development. The planned inspect/render paths use
`ffmpeg` and `ffprobe` as external executables; they are not bundled in this
repository. Install them from their official package sources if needed. The
CI installs FFmpeg from Ubuntu packages, Homebrew, or the full Chocolatey build
on Windows. The Linux runner also installs PipeWire development headers.
`scripts/check-media-toolchain.py` checks for both executables and the required
`libvpx-vp9` and `libopus` encoders. The actual minimum versions will be recorded
when the CLI contract is implemented.

The host-specific Agent Skills are authored once under `skills/`. Changes to
the CLI contract should update the canonical skills and the host support matrix
in the same change.
