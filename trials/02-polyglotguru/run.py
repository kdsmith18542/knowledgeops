"""Runs the trial: python3 run.py KNOWLEDGEOPS SAMAY OLD_DOCS NEW_DOCS WORK

KNOWLEDGEOPS and SAMAY are the built programs. WORK is a folder for the indexes and results;
Samay's own folder is never used. The questions are asked in four parts at the same time, and
the saved responses are then checked together.
"""
import json
import os
import pathlib
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

HERE = pathlib.Path(__file__).parent
SAMAY_VERSION = "samay 758ef5acefac8c3457523bd0dd7bf2f681b3b4dd"
knowledgeops, samay, old, new, work = sys.argv[1:]
work = pathlib.Path(work).resolve()
environment = {k: v for k, v in os.environ.items() if not k.startswith("SAMAY_")}
environment |= {"HOME": str(work / "home"), "SAMAY_DATA_DIR": str(work / "samay"), "SAMAY_OFFLINE": "1"}
(work / "home").mkdir(parents=True, exist_ok=True)
(work / "samay").mkdir(exist_ok=True)
suite = HERE / "suite.jsonl"
out = work / "check"


def check(suite_file, target, folder):
    command = [knowledgeops, "check", "--old", old, "--new", new, "--suite", suite_file, "--target", target, "--out", folder]
    result = subprocess.run(command, env=environment, capture_output=True, text=True)
    if result.returncode not in (0, 1, 2):
        sys.exit(result.stderr)
    return result


for version, folder in (("old", old), ("new", new)):
    db = work / f"{version}.db"
    if not db.exists():
        subprocess.run([samay, "index", "--project", folder, "--project-id", "polyglotguru", "--db", db], env=environment, check=True, stdout=subprocess.DEVNULL)

parts = work / "parts"
shutil.rmtree(parts, ignore_errors=True)
parts.mkdir()
target = parts / "samay.json"
target.write_text(json.dumps({
    "adapter": "command",
    "version": SAMAY_VERSION,
    "limit": 5,
    "command": [samay, "memory", "search", "{question}", "--project-id", "polyglotguru", "--db", "{db}", "--limit", "{limit}", "--json"],
    "old": {"db": str(work / "old.db")},
    "new": {"db": str(work / "new.db")},
    "response": {"text": "record.content", "document": "record.title", "document_pattern": r"^(.+?\.md)(?: \[lines .*\])?$", "score": "score"},
}))
lines = suite.read_text(encoding="utf-8").splitlines(keepends=True)
for i in range(4):
    (parts / f"{i}.jsonl").write_text("".join(lines[i::4]), encoding="utf-8")
with ThreadPoolExecutor(4) as pool:
    list(pool.map(lambda i: check(parts / f"{i}.jsonl", target, parts / f"out-{i}"), range(4)))
(parts / "responses.jsonl").write_text("".join((parts / f"out-{i}" / "responses.jsonl").read_text(encoding="utf-8") for i in range(4)), encoding="utf-8")
(parts / "saved.json").write_text(json.dumps({"adapter": "saved", "version": SAMAY_VERSION, "limit": 5, "file": "responses.jsonl"}))
print(check(suite, parts / "saved.json", out).stdout)
