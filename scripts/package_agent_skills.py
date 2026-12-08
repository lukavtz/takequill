"""Install the canonical Agent Skills collection into a host project directory."""

from __future__ import annotations

import argparse
import os
import shutil
import sys
import tempfile
from pathlib import Path


HOST_SKILL_PATHS = {
    "codex": Path(".agents/skills"),
    "claude": Path(".claude/skills"),
    "pi": Path(".agents/skills"),
    "omp": Path(".omp/skills"),
    "opencode": Path(".opencode/skills"),
    "agy": Path(".agents/skills"),
}


def install_skills(host: str, project_dir: Path, source_dir: Path) -> Path:
    """Copy all canonical skill files; allow identical reruns and reject conflicts."""
    if host not in HOST_SKILL_PATHS:
        raise ValueError(f"unsupported host {host!r}; choose from {', '.join(HOST_SKILL_PATHS)}")
    if not project_dir.is_dir():
        raise NotADirectoryError(f"project directory does not exist: {project_dir}")
    skill_files = sorted(path for path in source_dir.rglob("*") if path.is_file())
    has_skill_front_matter = all(
        (source_dir / skill / "SKILL.md").is_file()
        for skill in _skill_directories(source_dir)
    )
    if not skill_files or not has_skill_front_matter:
        raise ValueError(f"canonical skill collection is empty or invalid: {source_dir}")

    project_dir = project_dir.resolve()
    destination_root = project_dir / HOST_SKILL_PATHS[host]
    plan = [(path, destination_root / path.relative_to(source_dir)) for path in skill_files]
    for _, destination in plan:
        candidate = destination
        while candidate != project_dir:
            try:
                candidate.resolve().relative_to(project_dir)
            except ValueError as error:
                raise ValueError(f"destination escapes the project through a link: {candidate}") from error
            candidate = candidate.parent
    conflicts = [
        destination
        for source, destination in plan
        if destination.exists()
        and (not destination.is_file() or source.read_bytes() != destination.read_bytes())
    ]
    if conflicts:
        paths = ", ".join(str(path) for path in conflicts)
        raise FileExistsError(f"refusing to overwrite different existing content: {paths}")

    for source, destination in plan:
        if destination.exists():
            continue
        destination.parent.mkdir(parents=True, exist_ok=True)
        temporary_path = None
        try:
            with tempfile.NamedTemporaryFile(
                prefix=".takequill-",
                dir=destination.parent,
                delete=False,
            ) as temporary_file:
                temporary_path = Path(temporary_file.name)
            shutil.copyfile(source, temporary_path)
            shutil.copystat(source, temporary_path)
            try:
                os.link(temporary_path, destination)
            except FileExistsError as error:
                if destination.is_file() and source.read_bytes() == destination.read_bytes():
                    continue
                raise FileExistsError(
                    f"refusing to overwrite different existing content: {destination}"
                ) from error
        finally:
            if temporary_path is not None:
                temporary_path.unlink(missing_ok=True)
    return HOST_SKILL_PATHS[host]


def _skill_directories(source_dir: Path) -> list[Path]:
    return [path.parent for path in source_dir.rglob("SKILL.md")]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--host", choices=HOST_SKILL_PATHS, required=True)
    parser.add_argument("--project-dir", type=Path, required=True, help="existing project directory")
    parser.add_argument("--source-dir", type=Path, default=Path(__file__).resolve().parents[1] / "skills")
    args = parser.parse_args(argv)
    try:
        relative_destination = install_skills(args.host, args.project_dir.resolve(), args.source_dir.resolve())
    except (FileExistsError, NotADirectoryError, ValueError) as error:
        print(f"error: {error}", file=sys.stderr)
        return 2
    installed = args.project_dir.resolve() / relative_destination
    count = len(_skill_directories(args.source_dir.resolve()))
    print(f"Installed {count} canonical skills for {args.host} at {installed}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
