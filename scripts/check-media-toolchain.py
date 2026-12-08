#!/usr/bin/env python3
"""Fail unless FFmpeg, ffprobe, and the required VP9 encoder are available."""

from __future__ import annotations

import re
import shutil
import subprocess
import sys


def run_tool(name: str, *args: str) -> str:
    executable = shutil.which(name)
    if executable is None:
        raise RuntimeError(f"required executable was not found on PATH: {name}")

    result = subprocess.run(
        [executable, *args],
        check=False,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if result.returncode != 0:
        details = (result.stderr or result.stdout).strip()
        raise RuntimeError(f"{name} exited with {result.returncode}: {details}")
    return result.stdout + result.stderr


def main() -> int:
    try:
        ffmpeg_version = run_tool("ffmpeg", "-version").splitlines()[0]
        ffprobe_version = run_tool("ffprobe", "-version").splitlines()[0]
        encoders = run_tool("ffmpeg", "-hide_banner", "-encoders")
        for encoder in ("libvpx-vp9", "libopus"):
            if not re.search(rf"(?m)^\s*[A-Z.]{{6}}\s+{encoder}(?:\s|$)", encoders):
                raise RuntimeError(f"FFmpeg is missing the required {encoder} encoder")
    except (RuntimeError, IndexError) as error:
        print(f"media toolchain check failed: {error}", file=sys.stderr)
        return 1

    print(f"{ffmpeg_version}")
    print(f"{ffprobe_version}")
    print("required encoders available: libvpx-vp9, libopus")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
