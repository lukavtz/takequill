# Third-party notices

TakeQuill's original source and documentation are licensed under MIT by the
repository's `LICENSE`. That license does not relicense dependencies or assets.

The Rust dependency set is being established. The expected initial dependencies
(`serde`, `serde_json`, `image` with PNG support, and `tempfile`) offer MIT and/or
Apache-2.0 terms. Exact versions, license texts, and transitive dependencies
must be generated from the committed `Cargo.lock` before distributing binaries.
No third-party binaries or font assets are currently claimed by this notice.

FFmpeg and ffprobe are external programs in the initial development setup; they
are not included in this repository's binaries. If later packages bundle media
libraries or other assets, this file and the shipped package notices must name
each component, preserve its applicable notices, and identify its license. A
build or release must fail if required notices are missing.

No Cirro source tree, binaries, assets, or Capture skill text are included in
this project. The implementation and skill instructions are being written as
original work from the approved behavioral requirements and public platform
documentation.
