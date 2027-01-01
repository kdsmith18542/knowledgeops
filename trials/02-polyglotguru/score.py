"""Scores the check against the recorded results: python3 score.py OLD_DOCS NEW_DOCS CHECK_FOLDER

The rules are in PROTOCOL.md. Search losses are listed so that each can be read by hand.
"""
import json
import pathlib
import re
import sys

HERE = pathlib.Path(__file__).parent
old, new, folder = map(pathlib.Path, sys.argv[1:])


def flat(text):
    return re.sub(r"\s+", " ", text).strip()


def lines(path):
    return path.read_text(encoding="utf-8").splitlines()


right = dict(line.split("\t")[:2] for line in lines(HERE / "results.tsv"))
suite = {c["query_case_id"]: c for c in map(json.loads, lines(HERE / "suite.jsonl"))}
check = json.loads((folder / "check-result.json").read_text(encoding="utf-8"))
returned = {}
for r in map(json.loads, lines(folder / "responses.jsonl")):
    assert r["status"] == "ok", r
    returned[r["query_case_id"], r["document_version"]] = [(x["document"], x["text"]) for x in r["results"]]
tests = {t["query_case_id"]: t for t in check["tests"]}
assert right.keys() == suite.keys() == tests.keys()


def having(*types):
    return {f["query_case_id"] for f in check["findings"] if f["type"] in types}


def anchor(i):
    return suite[i]["evidence_anchors"][0]


def document(root, i):
    path = root / anchor(i)["document"]
    return path.read_text(encoding="utf-8") if path.exists() else None


def found(i, version):
    return any(d == anchor(i)["document"] and flat(anchor(i)["quote"]) in flat(t) for d, t in returned[i, version])


changed = {i for i in suite if document(old, i) != document(new, i)}
methods = {
    "simple rule": {i for i in suite if flat(anchor(i)["quote"]) not in flat(document(new, i) or "")},
    "the check": {i for i, t in tests.items() if t["label"] != "stable"} | having("lost_evidence", "outdated_evidence"),
    "labels alone": {i for i, t in tests.items() if t["label"] != "stable"},
    "five results differ": {i for i in suite if returned[i, "old"] != returned[i, "new"]},
    "file changed": changed,
}


def table(title, ids):
    outdated, current = ({i for i in ids if right[i] == r} for r in ("outdated", "current"))
    print(f"{title}: {len(outdated)} outdated, {len(current)} current\n| Method | Outdated found | False alarms |\n| --- | --- | --- |")
    for method, flagged in methods.items():
        alarms = len(current & flagged)
        print(f"| {method} | {len(outdated & flagged)} of {len(outdated)} | {alarms} of {len(current)} ({alarms / max(1, len(current)):.0%}) |")
    print()


table("All", suite.keys())
table("Changed files", changed)
table("Unchanged files", suite.keys() - changed)
for method in ("simple rule", "the check"):
    print("missed by", method, sorted(i for i in suite if right[i] == "outdated" and i not in methods[method]))
current = [i for i in suite if right[i] == "current"]
losses = [i for i in current if found(i, "old") and not found(i, "new")]
print("found in old and new:", sum(found(i, "old") for i in current), sum(found(i, "new") for i in current), "of", len(current))
print("reported as lost by the check, answer current:", sorted(having("lost_evidence") & set(current)))
print("search losses:", len(losses))
for i in losses:
    print(f"\n{i} {suite[i]['question']}\n  quote ({anchor(i)['document']}): {anchor(i)['quote']}")
    for d, t in returned[i, "new"]:
        print(f"  - {d}: {flat(t)[:300]}")
print("\nlabels:", check["test_counts"])
print("stable tests:", check["stable_comparison"])
