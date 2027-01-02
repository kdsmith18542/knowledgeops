"""Writes the benchmark's texts and queries from checkouts of their two sources. README.md describes both.

    python3 -I prepare.py --rust DIR --medquad DIR --out DIR

It writes texts.jsonl (id, source, text), queries.jsonl (id, text, expected) and embed.jsonl, which has the id and
text of both for DotProof.Embed. The same source commits always give the same bytes.
"""

import argparse
import hashlib
import json
import re
import xml.etree.ElementTree as ElementTree
from pathlib import Path

QUERIES = 24
MIN_WORDS, MAX_WORDS = 20, 300
# The search prompt published with Qwen3-Embedding, which DotProof's own search test uses too.
PROMPT = "Instruct: Given a web search query, retrieve relevant passages that answer the query\nQuery:"


def order(identifier):
    """A fixed order that has nothing to do with the contents."""
    return hashlib.sha256(identifier.encode()).hexdigest()


def rust(checkout):
    """One text per explanation of a compiler error, and the compiler's own messages as queries."""
    folder = "compiler/rustc_error_codes/src/error_codes"
    texts = [
        {"id": f"rust/{path.stem}", "source": f"{folder}/{path.name}", "text": path.read_text("utf-8").strip()}
        for path in sorted((checkout / folder).glob("E*.md"))
    ]
    queries = []
    for text in texts:
        code = text["id"].removeprefix("rust/")
        output = checkout / f"tests/ui/error-codes/{code}.stderr"
        if "no longer emitted" in text["text"] or not output.exists():
            continue
        message = re.search(rf"^error\[{code}\]: (.+)$", output.read_text("utf-8"), re.MULTILINE)
        if message:
            queries.append({"id": f"query/rust/{code}", "text": PROMPT + message[1], "expected": text["id"]})
    return texts, sorted(queries, key=lambda query: order(query["id"]))[:QUERIES]


def health(checkout):
    """One text per answer, headed by its topic, and the questions of some answers as queries, one per topic."""
    texts, queries = [], []
    for path in sorted((checkout / "7_SeniorHealth_QA").glob("*.xml")):
        document = ElementTree.parse(path).getroot()
        topic, candidates = document.findtext("Focus").strip(), []
        for pair in document.iter("QAPair"):
            question = pair.find("Question")
            answer = " ".join((pair.findtext("Answer") or "").split())
            if not MIN_WORDS <= len(answer.split()) <= MAX_WORDS:
                continue
            identifier = f"health/{question.get('qid')}"
            texts.append({"id": identifier, "source": document.get("url"), "text": f"{topic} {answer}"})
            asked = re.sub(r"[ ?]+$", "?", " ".join(question.text.split()))
            candidates.append({"id": f"query/{identifier}", "text": PROMPT + asked, "expected": identifier})
        queries += sorted(candidates, key=lambda query: order(query["id"]))[:1]
    return texts, sorted(queries, key=lambda query: order(query["id"]))[:QUERIES]


def write(path, rows):
    with path.open("w", encoding="utf-8", newline="\n") as out:
        for row in rows:
            out.write(json.dumps(row, ensure_ascii=False) + "\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--rust", type=Path, required=True)
    parser.add_argument("--medquad", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    texts, queries = [], []
    for more_texts, more_queries in (rust(options.rust), health(options.medquad)):
        if len(more_queries) != QUERIES:
            raise SystemExit(f"expected {QUERIES} queries, found {len(more_queries)}")
        texts += more_texts
        queries += more_queries
    options.out.mkdir(parents=True, exist_ok=True)
    write(options.out / "texts.jsonl", texts)
    write(options.out / "queries.jsonl", queries)
    write(options.out / "embed.jsonl", [{"id": row["id"], "text": row["text"]} for row in texts + queries])


if __name__ == "__main__":
    main()
