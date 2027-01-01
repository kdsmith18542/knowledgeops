#!/usr/bin/env python3
"""Turn the questions into a test suite. Each number is the section's place in sample.py's order.

    python3 make_suite.py sections.json SET questions.txt > suite.jsonl
"""

import json
import re
import sys

from sample import pick


def flat(text: str) -> str:
    return re.sub(r"\s+", " ", text).strip()


def main() -> None:
    revision = json.load(open(sys.argv[1], encoding="utf-8"))
    sections = pick(revision["sections"], sys.argv[2])
    for line in open(sys.argv[3], encoding="utf-8"):
        # A bar inside a field is written as \|.
        number, kind, question, quote, answer = (
            p.replace("\\|", "|").strip() for p in re.split(r"(?<!\\)\|", line.rstrip("\n")))
        section = sections[int(number) - 1]
        if flat(quote) not in flat(section["text"]):
            raise SystemExit(f"{number}: the quote is not in {section['document']}:{section['start_line']}: {quote}")
        print(json.dumps({
            "schema_version": "0.2.0",
            "query_case_id": f"{sys.argv[2]}-{int(number):03}",
            "question": question,
            "query_class": kind,
            "evidence_anchors": [{"document": section["document"], "heading_path": section["heading_path"], "quote": quote}],
            "expected_answer": answer,
            "confirmed_by": "claude",
            "confirmed_against_revision": revision["digest"],
        }, ensure_ascii=False))


if __name__ == "__main__":
    main()
