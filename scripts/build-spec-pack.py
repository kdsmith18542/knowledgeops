#!/usr/bin/env python3
"""Rebuild docs/MANIFEST.sha256 and the specification pack zip."""

from __future__ import annotations

import hashlib
import zipfile
from pathlib import Path

VERSION = "0.2.0"
PREFIX = "knowledgeops-spec-pack/"
DOCS = Path(__file__).resolve().parents[1] / "docs"
# Only these public files are packed. Anything else has to be added here.
PATTERNS = [
    "[0-9][0-9]-*.md",
    "CHANGELOG.md",
    "README.md",
    "docs/adr/ADR-*.md",
    "schemas/*.json",
]


def pack_files() -> list[str]:
    found = {p.relative_to(DOCS).as_posix() for pattern in PATTERNS for p in DOCS.glob(pattern)}
    return sorted(found)


def zip_path() -> Path:
    return DOCS / f"knowledgeops-spec-pack-{VERSION}.zip"


def main() -> int:
    contents = {name: (DOCS / name).read_bytes() for name in pack_files()}
    for name, data in contents.items():
        if b"\r" in data:
            raise SystemExit(f"{name} has Windows line endings; use LF")
    manifest = "".join(
        f"{hashlib.sha256(data).hexdigest()}  {name}\n" for name, data in contents.items()
    ).encode()
    (DOCS / "MANIFEST.sha256").write_bytes(manifest)
    contents["MANIFEST.sha256"] = manifest
    with zipfile.ZipFile(zip_path(), "w", zipfile.ZIP_DEFLATED) as archive:
        for name in sorted(contents):
            info = zipfile.ZipInfo(PREFIX + name, date_time=(1980, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o644 << 16
            archive.writestr(info, contents[name])
    print(f"packed {len(contents) - 1} files into {zip_path().name}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
