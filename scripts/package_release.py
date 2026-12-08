#!/usr/bin/env python3
"""Build deterministic skill-only release assets from the canonical collection."""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
import zipfile
from dataclasses import dataclass
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
CANONICAL_SKILLS = {
    "capture-screenshot",
    "edit-demo-video",
    "plan-demo",
    "record-demo",
    "takequill-setup",
    "verify-demo",
}
FIXED_ZIP_TIME = (1980, 1, 1, 0, 0, 0)


@dataclass(frozen=True)
class PackageResult:
    archive: Path
    checksum: Path
    manifest: Path
    file_count: int


def build_skills_archive(source_dir: Path, output_dir: Path) -> PackageResult:
    """Write stable archive, SHA-256 sidecar, and a per-file provenance manifest."""
    entries = list(source_dir.rglob("*"))
    if any(path.is_symlink() for path in entries):
        raise ValueError("skill collection must not contain symbolic links")
    skill_dirs = sorted(
        path for path in source_dir.iterdir() if path.is_dir() and (path / "SKILL.md").is_file()
    )
    names = {path.name for path in skill_dirs}
    if names != CANONICAL_SKILLS:
        missing = sorted(CANONICAL_SKILLS - names)
        extra = sorted(names - CANONICAL_SKILLS)
        raise ValueError(f"canonical skill set mismatch; missing={missing}, extra={extra}")
    files = sorted(
        path for skill_dir in skill_dirs for path in skill_dir.rglob("*") if path.is_file()
    )
    if not files:
        raise ValueError("canonical skill collection is empty")

    manifest_files = [
        {
            "path": path.relative_to(source_dir).as_posix(),
            "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
        }
        for path in files
    ]
    output_dir.mkdir(parents=True, exist_ok=True)
    archive = output_dir / "takequill-skills.zip"
    checksum = output_dir / "takequill-skills.zip.sha256"
    manifest = output_dir / "takequill-skills-manifest.json"

    # Stored entries avoid compressor-version differences in release bytes.
    with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_STORED) as bundle:
        for path in files:
            info = zipfile.ZipInfo(path.relative_to(source_dir).as_posix(), FIXED_ZIP_TIME)
            info.compress_type = zipfile.ZIP_STORED
            info.create_system = 3
            info.external_attr = (0o100644 & 0xFFFF) << 16
            bundle.writestr(info, path.read_bytes(), compress_type=zipfile.ZIP_STORED)

    archive_hash = hashlib.sha256(archive.read_bytes()).hexdigest()
    checksum.write_text(f"{archive_hash}  {archive.name}\n", encoding="ascii", newline="\n")
    document = {
        "format_version": 1,
        "artifact": archive.name,
        "sha256": archive_hash,
        "skill_count": len(names),
        "files": manifest_files,
    }
    manifest.write_text(json.dumps(document, indent=2, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")
    return PackageResult(archive, checksum, manifest, len(names))


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--skills-dir", type=Path, default=ROOT / "skills")
    parser.add_argument("--output-dir", type=Path, default=ROOT / "dist")
    args = parser.parse_args(argv)
    try:
        result = build_skills_archive(args.skills_dir.resolve(), args.output_dir.resolve())
    except (OSError, ValueError) as error:
        print(f"error: {error}", file=sys.stderr)
        return 2
    print(f"Packaged {result.file_count} skills: {result.archive}")
    print(f"SHA-256: {result.checksum}")
    print(f"Manifest: {result.manifest}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
