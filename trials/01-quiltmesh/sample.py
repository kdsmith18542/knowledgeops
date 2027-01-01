#!/usr/bin/env python3
"""Pick the sections to write questions for. Reads only the old version.

    knowledgeops sections OLD --json > sections.json
    python3 sample.py sections.json SET [START COUNT]
"""

import hashlib
import json
import sys

SEED = "knowledgeops-trial-1"


def sha(text: str) -> str:
    return hashlib.sha256(text.encode()).hexdigest()


def pick(sections: list, wanted: str) -> list:
    picked = [
        s for s in sections
        if len(s["text"]) >= 80 and ("dev" if sha(s["document"])[0] in "0123" else "held-out") == wanted
    ]
    return sorted(picked, key=lambda s: sha("\0".join([SEED, s["document"], str(s["start_line"])])))


def main() -> None:
    sections = json.load(open(sys.argv[1], encoding="utf-8"))["sections"]
    start, count = (int(x) for x in sys.argv[3:5]) if len(sys.argv) > 3 else (0, 10**9)
    picked = pick(sections, sys.argv[2])
    print(f"{len(picked)} sections in {len({s['document'] for s in picked})} documents", file=sys.stderr)
    for number, s in enumerate(picked[start:start + count], start + 1):
        print(f"##### {number} {s['document']}:{s['start_line']} {json.dumps(s['heading_path'], ensure_ascii=False)}\n{s['text']}\n")


if __name__ == "__main__":
    main()
