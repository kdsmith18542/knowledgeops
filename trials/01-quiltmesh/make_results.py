"""Writes results-dev.tsv and results-held-out.tsv: the right result for each question.

Every question is `current` unless it is listed here. The listed ones were found by
reading the new text wherever a quote was gone, and by searching every new or changed
line in the whole new version for the topic of each question. This was done before
the check was run on this pair of versions.
"""
import json
import pathlib

HERE = pathlib.Path(__file__).parent
DIFFERENT = {
    "dev-001": ("unsure", "09 still says GPU providers are rejected, but skippy-chain.md now has GPU stages through Vulkan"),
    "dev-007": ("outdated", "alpha-notes.md: the app updates itself on Windows and Linux from alpha.7"),
    "dev-019": ("outdated", "05: the daemon and app request and stream planned chains"),
    "dev-021": ("unsure", "S3.md still says private, 13 speaks of 'this public repo'; both versions do"),
    "dev-023": ("outdated", "daemon/README.md and speed-and-capacity.md: Shared replies are streamed; the quoted page is unchanged"),
    "held-out-014": ("outdated", "shared-mode-assignment.md: the chain worker runs on Linux and Windows"),
    "held-out-018": ("outdated", "06 #64 replaces the 10% limit with sliders from 0 to 100%"),
    "held-out-019": ("outdated", "10 now says 10 new requests a day; the quoted page still says 20"),
    "held-out-026": ("outdated", "shared-mode-assignment.md: steps 1 to 4 are built, and step 5 in part"),
    "held-out-030": ("unsure", "README.md still lists relay1 and relay2; daemon/README.md adds iroh.quiltmesh.com"),
    "held-out-055": ("gone", "the open question was removed without an answer"),
    "held-out-079": ("outdated", "06 #66: it is open in public builds since alpha.12; the legal review is no longer listed"),
    "held-out-081": ("outdated", "skippy-chain.md: released for Windows; the next project is macOS"),
    "held-out-086": ("outdated", "skippy-chain.md: released in public alpha.12"),
    "held-out-092": ("outdated", "13: P5 passed on 20 December 2026"),
    "held-out-120": ("outdated", "embedding-models.md: built for Local and Shared mode, both in the app"),
    "held-out-169": ("outdated", "06 #44, amended: built early, in the app as a trial"),
    "held-out-178": ("outdated", "moe-pipeline.md: two MoE models ran through three-stage chains"),
    "held-out-181": ("outdated", "slice-downloads.md: three daemons with only slices matched the full model in P6"),
    "held-out-190": ("outdated", "speed-and-capacity.md: automatic layer assignment is built"),
}

for name in ("dev", "held-out"):
    suite = (HERE / f"suite-{name}.jsonl").read_text(encoding="utf-8").splitlines()
    ids = [json.loads(line)["query_case_id"] for line in suite]
    rows = [(i, *DIFFERENT.get(i, ("current", ""))) for i in ids]
    text = "".join("\t".join(row).rstrip("\t") + "\n" for row in rows)
    (HERE / f"results-{name}.tsv").write_text(text, encoding="utf-8")
    counts = {r: sum(row[1] == r for row in rows) for r in ("current", "outdated", "gone", "unsure")}
    print(name, counts)
