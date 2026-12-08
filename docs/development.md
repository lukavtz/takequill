# Development setup

The repository pins its Rust toolchain in `rust-toolchain.toml`. Install that
toolchain and the `rustfmt` and `clippy` components named there, then run:

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

The CLI is still under development. The planned inspect/render paths use
`ffmpeg` and `ffprobe` as external executables; they are not bundled in this
repository. Install them from their official package sources if needed. The
actual minimum versions and CI installation steps will be recorded when the
CLI contract is implemented.

The host-specific Agent Skills are authored once under `skills/`. Changes to
the CLI contract should update the canonical skills and the host support matrix
in the same change.
