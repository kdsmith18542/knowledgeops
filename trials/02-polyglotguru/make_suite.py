"""Turns the questions into a test suite: python3 make_suite.py sections.json OLD NEW > suite.jsonl"""
import json
import pathlib
import re
import sys

from sample import pick


def flat(text):
    return re.sub(r"\s+", " ", text).strip()


def questions():
    for line in pathlib.Path(__file__).with_name("questions.txt").read_text(encoding="utf-8").splitlines():
        # A bar inside a field is written as \|.
        yield [p.replace("\\|", "|").strip() for p in re.split(r"(?<!\\)\|", line)]


if __name__ == "__main__":
    revision = json.load(open(sys.argv[1], encoding="utf-8"))
    sections = pick(revision["sections"], *sys.argv[2:4])
    bad = []
    for number, kind, question, quote, answer in questions():
        section = sections[int(number) - 1]
        if flat(quote) not in flat(section["text"]):
            bad.append(f"{number}: not in {section['document']}:{section['start_line']}: {quote}")
            continue
        print(json.dumps({
            "schema_version": "0.2.0",
            "query_case_id": f"q-{int(number):03}",
            "question": question,
            "query_class": kind,
            "evidence_anchors": [{"document": section["document"], "heading_path": section["heading_path"], "quote": quote}],
            "expected_answer": answer,
            "confirmed_by": "claude",
            "confirmed_against_revision": revision["digest"],
        }, ensure_ascii=False))
    if bad:
        raise SystemExit("\n".join(bad))
