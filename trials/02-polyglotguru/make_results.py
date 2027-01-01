"""Writes results.tsv: the right result for each question, judged from the sheet.

Every question is `current` unless it is listed here. Results were decided and
committed before any rule or the check was run on these two versions.
"""
import json
import pathlib

HERE = pathlib.Path(__file__).parent
DIFFERENT = {
    14: ("outdated", "CONTRACTS-V1.md: `pcara schemas` writes eighteen files; the audit page still says twelve"),
    19: ("outdated", "P3-AI.md: thirteen conformance tests"),
    25: ("outdated", "SNAPSHOT-0.2-MIGRATION.md adds more inputs; the old version already said so"),
    35: ("outdated", "README.md and CHANGELOG.md: Solana/Anchor, CosmWasm and ink! are recognised too"),
    39: ("outdated", "ADR-0011 was accepted on 22 December 2026"),
    48: ("outdated", "G0-G1-REVIEW.md: G0 passed on 5 December; the old version already said so"),
    56: ("outdated", "P3-SARIF.md: four tests"),
    112: ("outdated", "an opt-in sandboxed worker can now run repository code"),
    117: ("outdated", "ADR-0027: the worker policy is approved and the worker exists"),
    123: ("outdated", "ADR-0019 was accepted on 22 December 2026"),
    126: ("outdated", "the worker was built under ADR-0027; ADR-0022's own page still says disabled"),
    133: ("outdated", "fuzz/README.md lists six targets; the changelog entry still says four"),
    148: ("outdated", "ADR-0027 is the owner-approved policy"),
    163: ("outdated", "README.md: the PolyForge module is built; only the external file exchange waits"),
    205: ("outdated", "ADR-0012 was accepted on 22 December 2026"),
    206: ("outdated", "`pcara cryptosec worker run` can; ADR-0022's own page still says none does"),
    208: ("outdated", "ADR-0018 was accepted on 22 December 2026"),
    220: ("outdated", "the owner decision was made in ADR-0027, so the gate no longer stands"),
}

ids = [json.loads(line)["query_case_id"] for line in (HERE / "suite.jsonl").read_text(encoding="utf-8").splitlines()]
rows = [(i, *DIFFERENT.get(int(i[2:]), ("current", ""))) for i in ids]
(HERE / "results.tsv").write_text("".join("\t".join(row).rstrip("\t") + "\n" for row in rows), encoding="utf-8")
print({r: sum(row[1] == r for row in rows) for r in ("current", "outdated", "gone", "unsure")})
