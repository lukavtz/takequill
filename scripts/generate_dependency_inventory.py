#!/usr/bin/env python3
"""Generate locked, target-specific Rust dependency and license-file inventories."""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
OUTPUT_DIR = ROOT / "docs" / "dependency-inventory"
TARGETS = (
    "x86_64-pc-windows-msvc",
    "aarch64-apple-darwin",
    "x86_64-unknown-linux-gnu",
)
LICENSE_PREFIXES = ("LICENSE", "COPYING", "NOTICE", "COPYRIGHT", "UNLICENSE")


def run_metadata(target: str) -> dict:
    command = [
        "cargo",
        "metadata",
        "--format-version",
        "1",
        "--locked",
        "--filter-platform",
        target,
    ]
    result = subprocess.run(
        command,
        cwd=ROOT,
        check=False,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if result.returncode != 0:
        raise RuntimeError(f"{' '.join(command)} failed:\n{result.stderr}")
    return json.loads(result.stdout)


def package_license_files(package: dict) -> list[dict[str, str]]:
    crate_root = Path(package["manifest_path"]).parent
    candidates: set[Path] = set()
    declared = package.get("license_file")
    if declared:
        declared_path = Path(declared)
        candidates.add(declared_path if declared_path.is_absolute() else crate_root / declared_path)
    try:
        candidates.update(
            path
            for path in crate_root.iterdir()
            if path.is_file() and path.name.upper().startswith(LICENSE_PREFIXES)
        )
    except OSError:
        pass

    files = []
    for path in sorted(candidates):
        if not path.is_file():
            continue
        try:
            relative = path.relative_to(crate_root).as_posix()
            digest = hashlib.sha256(path.read_bytes()).hexdigest()
        except (OSError, ValueError):
            continue
        files.append({"path": relative, "sha256": digest})
    return files


def inventory_for_target(target: str) -> dict:
    metadata = run_metadata(target)
    resolve = metadata.get("resolve")
    if not resolve or not resolve.get("root"):
        raise RuntimeError("Cargo metadata did not include a resolved root package")

    root_id = resolve["root"]
    nodes = {node["id"]: node for node in resolve["nodes"]}
    packages = {package["id"]: package for package in metadata["packages"]}
    if root_id not in nodes or root_id not in packages:
        raise RuntimeError("Cargo metadata root package is missing from the dependency graph")

    visited: set[str] = set()
    pending = [root_id]
    while pending:
        package_id = pending.pop()
        if package_id in visited:
            continue
        visited.add(package_id)
        for dependency in nodes[package_id].get("deps", []):
            kinds = dependency.get("dep_kinds", [])
            if kinds and all(kind.get("kind") == "dev" for kind in kinds):
                continue
            dependency_id = dependency["pkg"]
            if dependency_id not in nodes or dependency_id not in packages:
                raise RuntimeError(f"Cargo metadata is missing dependency node {dependency_id}")
            pending.append(dependency_id)

    root = packages[root_id]
    rows = []
    for package_id in visited - {root_id}:
        package = packages[package_id]
        rows.append(
            {
                "name": package["name"],
                "version": package["version"],
                "license": package.get("license"),
                "license_file": package.get("license_file"),
                "source": package.get("source"),
                "license_text_files": package_license_files(package),
            }
        )
    rows.sort(key=lambda row: (row["name"].casefold(), row["version"], row["source"] or ""))
    return {
        "format_version": 1,
        "target": target,
        "root": {"name": root["name"], "version": root["version"]},
        "dependency_count": len(rows),
        "dependencies": rows,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="fail if checked-in inventories are stale")
    parser.add_argument("--targets", nargs="+", choices=TARGETS, default=TARGETS)
    arguments = parser.parse_args()

    failed = False
    for target in arguments.targets:
        destination = OUTPUT_DIR / f"{target}.json"
        try:
            document = inventory_for_target(target)
        except (RuntimeError, json.JSONDecodeError, KeyError) as error:
            print(f"{target}: inventory generation failed: {error}", file=sys.stderr)
            failed = True
            continue
        rendered = json.dumps(document, indent=2, ensure_ascii=False) + "\n"
        if arguments.check:
            try:
                current = destination.read_text(encoding="utf-8")
            except OSError:
                current = ""
            if current != rendered:
                print(f"{target}: {destination.relative_to(ROOT)} is stale", file=sys.stderr)
                failed = True
            else:
                print(f"{target}: inventory is current ({document['dependency_count']} packages)")
        else:
            OUTPUT_DIR.mkdir(parents=True, exist_ok=True)
            destination.write_text(rendered, encoding="utf-8", newline="\n")
            print(f"{target}: wrote {destination.relative_to(ROOT)} ({document['dependency_count']} packages)")

    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
