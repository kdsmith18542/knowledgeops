"""Scores a check against the recorded results: python3 score.py OLD_DOCS NEW_DOCS CHECK_FOLDER dev|held-out

The rules are in PROTOCOL.md, under "What is counted".
"""
import json
import pathlib
import re
import sys

HERE = pathlib.Path(__file__).parent
old, new, folder, name = sys.argv[1:]
old, new, folder = pathlib.Path(old), pathlib.Path(new), pathlib.Path(folder)


def flat(text):
    return re.sub(r"\s+", " ", text).strip()


right = dict(line.split("\t")[:2] for line in (HERE / f"results-{name}.tsv").read_text(encoding="utf-8").splitlines())
suite = {c["query_case_id"]: c for c in map(json.loads, (HERE / f"suite-{name}.jsonl").read_text(encoding="utf-8").splitlines())}
check = json.loads((folder / "check-result.json").read_text(encoding="utf-8"))
returned = {}
for line in (folder / "responses.jsonl").read_text(encoding="utf-8").splitlines():
    r = json.loads(line)
    assert r["status"] == "ok", r
    returned[r["query_case_id"], r["document_version"]] = [(x["document"], x["text"]) for x in r["results"]]
tests = {t["query_case_id"]: t for t in check["tests"]}
assert right.keys() == suite.keys() == tests.keys()


def having(*types):
    return {f["query_case_id"] for f in check["findings"] if f["type"] in types}


def document(root, case):
    path = root / case["evidence_anchors"][0]["document"]
    return path.read_text(encoding="utf-8") if path.exists() else None


risk = {i for i, t in tests.items() if t["label"] != "stable"} | having("lost_evidence", "outdated_evidence")
methods = {
    "at risk (the check)": risk,
    "five results differ": {i for i in suite if returned[i, "old"] != returned[i, "new"]},
    "file changed": {i for i, c in suite.items() if document(old, c) != document(new, c)},
    "quote changed": {i for i, c in suite.items() if flat(c["evidence_anchors"][0]["quote"]) not in flat(document(new, c) or "")},
    "at risk, or new text": risk | having("new_evidence"),
}


def table(ids):
    of = {r: {i for i in ids if right[i] == r} for r in ("outdated", "current", "gone", "unsure")}
    print({r: len(v) for r, v in of.items()})
    print("| Method | Outdated found | Missed | False alarms | Gone | Unsure |\n| --- | --- | --- | --- | --- | --- |")
    for method, flagged in methods.items():
        found, alarms = len(of["outdated"] & flagged), len(of["current"] & flagged)
        print(f"| {method} | {found} of {len(of['outdated'])} | {len(of['outdated']) - found} | {alarms} of {len(of['current'])} ({alarms / max(1, len(of['current'])):.0%}) "
              f"| {len(of['gone'] & flagged)} of {len(of['gone'])} | {len(of['unsure'] & flagged)} of {len(of['unsure'])} |")
    print("missed by the check:", sorted(of["outdated"] - risk), "\n")


table(suite)
if name == "held-out":
    first = {i for i in suite if int(i.rsplit("-", 1)[1]) <= 91}
    print("First 90:")
    table(first)
    print("Extra 50:")
    table(suite.keys() - first)
print("labels:", check["test_counts"])
print("stable tests:", check["stable_comparison"])
