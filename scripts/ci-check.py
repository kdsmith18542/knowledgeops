#!/usr/bin/env python3
"""Validate the KnowledgeOps specification pack and repository presentation."""

from __future__ import annotations

import hashlib
import json
import re
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REQUIRED = [
    "README.md",
    "SECURITY.md",
    "CHANGELOG.md",
    "docs/development.md",
    "docs/README.md",
    "docs/CHANGELOG.md",
    "docs/MANIFEST.sha256",
    "docs/knowledgeops-spec-pack-0.1.0.zip",
    ".gitattributes",
    ".gitignore",
    ".github/dependabot.yml",
    ".github/workflows/ci.yml",
    "scripts/ci-check.py",
]
LINK_DOCS = [
    "README.md",
    "SECURITY.md",
    "CHANGELOG.md",
    "docs/development.md",
    "docs/README.md",
]
SHA_PIN_RE = re.compile(r"^[^@\s]+@[0-9a-f]{40}$")
LINK_RE = re.compile(r"\[[^\]]*\]\(([^)]+)\)")


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def main() -> int:
    errors: list[str] = []

    def check(condition: bool, message: str) -> None:
        if not condition:
            errors.append(message)

    for relative in REQUIRED:
        check((ROOT / relative).is_file(), f"missing required file: {relative}")

    manifest_path = ROOT / "docs" / "MANIFEST.sha256"
    entries: list[tuple[str, str]] = []
    if manifest_path.is_file():
        for number, line in enumerate(manifest_path.read_text(encoding="utf-8").splitlines(), 1):
            stripped = line.strip()
            if not stripped:
                continue
            parts = stripped.split(None, 1)
            if len(parts) != 2:
                errors.append(f"docs/MANIFEST.sha256:{number}: malformed line")
                continue
            digest, relative = parts[0], parts[1].strip()
            entries.append((relative, digest))
            path = ROOT / "docs" / relative
            if not path.is_file():
                errors.append(f"manifest file missing: docs/{relative}")
                continue
            actual = sha256(path.read_bytes())
            check(actual == digest, f"manifest hash mismatch: docs/{relative}")

    zip_path = ROOT / "docs" / "knowledgeops-spec-pack-0.1.0.zip"
    if zip_path.is_file() and manifest_path.is_file():
        with zipfile.ZipFile(zip_path) as archive:
            names = set(archive.namelist())
            prefix = "knowledgeops-spec-pack/"
            manifest_member = f"{prefix}MANIFEST.sha256"
            check(manifest_member in names, f"zip missing {manifest_member}")
            if manifest_member in names:
                check(
                    archive.read(manifest_member) == manifest_path.read_bytes(),
                    "zip MANIFEST.sha256 differs from docs/MANIFEST.sha256",
                )
            for relative, digest in entries:
                member = f"{prefix}{relative}"
                if member not in names:
                    errors.append(f"zip missing manifest entry: {member}")
                    continue
                check(
                    sha256(archive.read(member)) == digest,
                    f"zip content differs from manifest: {member}",
                )

    for path in sorted((ROOT / "docs" / "schemas").glob("*.json")):
        try:
            json.loads(path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as error:
            errors.append(f"invalid JSON: {path.relative_to(ROOT)}: {error}")

    for relative in LINK_DOCS:
        path = ROOT / relative
        if not path.is_file():
            continue
        text = path.read_text(encoding="utf-8")
        for target in LINK_RE.findall(text):
            target = target.split("#", 1)[0].split("?", 1)[0].strip()
            if not target or target.startswith(("http://", "https://", "mailto:")):
                continue
            if target.startswith("<") and target.endswith(">"):
                target = target[1:-1]
            resolved = (path.parent / target).resolve()
            if not resolved.exists():
                errors.append(f"broken relative link in {relative}: {target}")

    workflows = sorted((ROOT / ".github" / "workflows").glob("*.yml"))
    check(bool(workflows), "no workflow files found")
    for workflow in workflows:
        for reference in re.findall(r"uses:\s*([^\s#]+)", workflow.read_text(encoding="utf-8")):
            if reference.startswith("./"):
                continue
            check(
                bool(SHA_PIN_RE.match(reference)),
                f"{workflow.relative_to(ROOT)}: action not pinned to a full SHA: {reference}",
            )
    dependabot = ROOT / ".github" / "dependabot.yml"
    if dependabot.is_file():
        check(
            "package-ecosystem: github-actions" in dependabot.read_text(encoding="utf-8"),
            ".github/dependabot.yml does not configure github-actions",
        )

    if errors:
        print("repository checks failed:", file=sys.stderr)
        for error in errors:
            print(f"- {error}", file=sys.stderr)
        return 1
    print(f"repository checks passed: {len(entries)} spec-pack files verified")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
