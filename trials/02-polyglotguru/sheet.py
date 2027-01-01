"""Prints a sheet for deciding the right results: python3 sheet.py SUITE NEW

Every question gets the same treatment: the two passages of the new version that
fit best in its own document, and the four that fit best anywhere else. Nothing
says whether a file, a section or a quote changed.
"""
import collections
import json
import math
import pathlib
import re
import sys

STOP = set("a an and are as at be by can do does for from has have how i in is it its many may of on one or so the to was were what when where which who why will with".split())


def words(text):
    return [w for w in re.findall(r"[a-z0-9]+(?:\.[0-9]+)*", text.lower()) if w not in STOP]


def passages(root):
    for path in sorted(pathlib.Path(root).rglob("*.md")):
        name, heading, block = path.relative_to(root).as_posix(), "", []
        for line in path.read_text(encoding="utf-8").splitlines() + [""]:
            title = re.match(r"#{1,6} (.*)", line)
            starts = re.match(r"\s*([-*|]|\d+\.) ", line)
            if block and (title or starts or not line.strip()):
                yield name, heading, " ".join(block)
                block = []
            if title:
                heading = title[1]
            elif line.strip():
                block.append(line.strip())


if __name__ == "__main__":
    texts = list(passages(sys.argv[2]))
    counts = [collections.Counter(words(f"{n} {h} {t}")) for n, h, t in texts]
    seen = collections.Counter(w for c in counts for w in c)
    mean = sum(sum(c.values()) for c in counts) / len(counts)

    def score(c, query):
        size = 0.4 + 0.8 * sum(c.values()) / mean
        return sum(math.log(1 + (len(counts) - seen[w] + .5) / (seen[w] + .5)) * c[w] * 2.2 / (c[w] + size) for w in query if c[w])

    for line in open(sys.argv[1], encoding="utf-8"):
        test = json.loads(line)
        query = set(words(f"{test['question']} {test['expected_answer']}"))
        anchor = test["evidence_anchors"][0]
        best = sorted(range(len(texts)), key=lambda i: -score(counts[i], query))
        own = [i for i in best if texts[i][0] == anchor["document"]][:2]
        other = [i for i in best if texts[i][0] != anchor["document"]][:4]
        print(f"## {test['query_case_id']} [{anchor['document']} > {anchor['heading_path'][-1] if anchor['heading_path'] else ''}]\nQ: {test['question']}\nOld answer: {test['expected_answer']}")
        for i in own + other:
            name, heading, text = texts[i]
            limit = 380 if i in own else 230
            spots = [m.start() for m in re.finditer(r"\S+", text)]
            start = max(spots, key=lambda s: len(query & set(words(text[s:s + limit])))) if len(text) > limit else 0
            print(f"- {name.removeprefix('docs/')} > {heading[:60]}: {text[start:start + limit]}")
        print()
