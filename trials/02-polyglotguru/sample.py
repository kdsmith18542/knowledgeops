"""Prints the sampled sections in a mixed order: python3 sample.py sections.json OLD NEW [START COUNT]

Which sections are in changed files is used for the sample and never printed.
"""
import hashlib
import json
import pathlib
import sys

SEED = "knowledgeops-trial-2"


def order(section):
    return hashlib.sha256("\0".join([SEED, section["document"], str(section["start_line"])]).encode()).hexdigest()


def changed(document, old, new):
    a, b = pathlib.Path(old, document), pathlib.Path(new, document)
    return not b.exists() or a.read_bytes() != b.read_bytes()


def pick(sections, old, new):
    long = sorted((s for s in sections if len(s["text"]) >= 80), key=order)
    differs = {d: changed(d, old, new) for d in {s["document"] for s in long}}
    sample = [s for s in long if differs[s["document"]]] + [s for s in long if not differs[s["document"]]][:75]
    return sorted(sample, key=order)


if __name__ == "__main__":
    picked = pick(json.load(open(sys.argv[1], encoding="utf-8"))["sections"], *sys.argv[2:4])
    start, count = (int(x) for x in sys.argv[4:6]) if len(sys.argv) > 4 else (0, len(picked))
    for number, s in enumerate(picked[start:start + count], start + 1):
        print(f"##### {number} {s['document']} > {' > '.join(s['heading_path'])}\n{s['text']}\n")
