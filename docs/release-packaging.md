# Release packaging

Русская версия: [сборка релиза](ru/release-packaging.md).

## Portable skill archive

Build the standalone archive from the six canonical skill directories (each
must contain `SKILL.md`, and any supporting files in that directory are
included):

```sh
python scripts/package_release.py
```

This writes `dist/takequill-skills.zip`, its SHA-256 sidecar, and a JSON
manifest with the archive digest and each included file digest. The archive has
fixed entry ordering, timestamps, and permissions; entries are stored without
compression so the bytes do not depend on a compressor version. The builder
rejects a missing or extra skill definition. Rebuild and compare the three
outputs to check reproducibility:

```sh
python scripts/package_release.py --output-dir dist/repro-check
```

The archive contains agent instructions only. It does not contain the TakeQuill
executable, font, FFmpeg, or ffprobe.

## Binary packages remain gated

Do not publish Windows or Linux binary archives from this repository yet. The
checked-in target inventories record Cargo's locked dependency graph and hash
license-like files that exist in the downloaded crate sources. They are
provenance data, not a review of SPDX expressions, attribution obligations,
complete license text, or what a binary archive must ship. `THIRD_PARTY_NOTICES.md`
records that the dependency and asset notice audit is incomplete.

Before adding binary archives, complete and review a target-specific license
report, copy all required license and notice texts into the package, include
the Noto Sans font and its OFL text where required, and record the external
FFmpeg/ffprobe prerequisites without bundling them. A report generator such as
`cargo-about` can produce dependency license output from the locked graph, but
its report still needs human review. Keep target selection explicit for each
archive; an all-target union is not a substitute for checking each shipped
target. The current target set is Windows MSVC x64 and Linux GNU x64 (plus
macOS arm64 for inventory purposes).

The skill archive can be built locally without platform capture evidence. It
does not establish that the v0.1.0 release gates have passed. Do not tag or
publish a release until the approved plan's live desktop, host installation,
and CI gates are confirmed for the exact release commit.
