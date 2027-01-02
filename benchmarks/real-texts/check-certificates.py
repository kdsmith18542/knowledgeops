"""Check the benchmark's certificates with a second implementation.

    python3 -I benchmarks/real-texts/check-certificates.py TEXTS.jsonl VECTORS.jsonl CERTIFICATES

Shares no code with the Rust crate: it follows docs/design.md with Python's integers, fractions and hashes. It builds the
index root of each pack from the texts and vectors, checks every certificate in the folder against it, decides every bound
exactly, and compares the hits with a full search of the original vectors.
"""

import base64
import functools
import hashlib
import json
import sys
from concurrent.futures import ProcessPoolExecutor
from fractions import Fraction
from math import isqrt
from pathlib import Path

PACKS = {"rust": ("rust/",), "health": ("health/",), "both": ("rust/", "health/")}


def hash_domain(domain, *parts):
    data = domain.encode() + b"\0" + len(parts).to_bytes(8, "little")
    return hashlib.sha256(data + b"".join(len(p).to_bytes(8, "little") + p for p in parts)).digest()


def merkle_root(leaves):
    while len(leaves) & (len(leaves) - 1):
        leaves = [*leaves, hash_domain("knowledgeops:empty-leaf:v1")]
    while len(leaves) > 1:
        leaves = [hash_domain("knowledgeops:node:v1", *pair) for pair in zip(leaves[::2], leaves[1::2])]
    return leaves[0]


def little(number, length):
    return number.to_bytes(length, "little", signed=number < 0)


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def root_up(number):
    root = isqrt(number)
    return root + (root * root != number)


def signed_square(number):
    """Keeps the order of numbers, so that cosines can be compared without square roots."""
    return number * abs(number)


def rounded(vector):
    """The code of a vector, its squared length and their dot product."""
    largest = max(map(abs, vector))
    steps = [256 * abs(x) // largest for x in vector]
    best = None
    for width in range(1, 33):
        sizes = [2 * min(7, step // width) + 1 for step in steps]
        code = [-size if x < 0 else size for size, x in zip(sizes, vector)]
        cosine = Fraction(dot(code, vector) ** 2, dot(code, code))
        if best is None or cosine > best[0]:
            best = cosine, code
    return best[1], dot(vector, vector), dot(best[1], vector)


def index_leaf(entry_leaf, code, norm, product):
    numbers = [(c + 15) // 2 for c in code] + [0] * (len(code) % 2)
    packed = bytes(low + 16 * high for low, high in zip(numbers[::2], numbers[1::2]))
    return hash_domain("knowledgeops:rounded-leaf:v1", entry_leaf, little(norm, 16), little(product, 16), packed)


def corpus_leaf(entry):
    return hash_domain("knowledgeops:corpus-leaf:v1", *(entry[name].encode() for name in ("id", "source", "text")))


def entry_leaf(name, corpus, vector, model):
    data = b"".join(little(x, 4) for x in vector)
    return hash_domain("knowledgeops:entry-leaf:v1", corpus, hash_domain("knowledgeops:vector-leaf:v1", name.encode(), model, data))


def model_digest(model):
    names = ("name", "weights_sha256", "config_sha256", "tokenizer_sha256", "arithmetic")
    texts = b"".join(little(len(model[name].encode()), 8) + model[name].encode() for name in names)
    numbers = little(model["activation_bits"], 2) + little(model["dimension"], 8)
    return hash_domain("knowledgeops:model-binding:v1", texts + numbers)


def pack_root(header):
    roots = header["roots"]
    return hash_domain(
        "knowledgeops:pack-root:v2", header["format"].encode(), model_digest(header["model"]),
        *(header[name].encode() for name in ("vector_encoding", "ranking", "chunking")), little(roots["entry_count"], 8),
        *(roots[name].encode() for name in ("corpus_root", "vector_root", "leaf_root", "index_root")),
    ).hex()  # fmt: skip


def unpack_vector(text, length):
    data = base64.b64decode(text, validate=True)
    width, bits = data[0], int.from_bytes(data[1:], "little")
    assert len(data) == 1 + (length * width + 7) // 8 and bits >> (length * width) == 0
    numbers = [bits >> (width * i) & ((1 << width) - 1) for i in range(length)]
    return [(n >> 1) ^ -(n & 1) for n in numbers]


def unpack_code(text, length):
    data = base64.b64decode(text, validate=True)
    assert len(data) == (length + 1) // 2
    numbers = [n for byte in data for n in (byte & 15, byte >> 4)]
    assert not any(numbers[length:])
    return [2 * n - 15 for n in numbers[:length]]


@functools.cache
def inputs(texts, vectors):
    lines = lambda path: map(json.loads, Path(path).read_text(encoding="utf-8").splitlines())
    decode = lambda text: memoryview(base64.b64decode(text)).cast("i").tolist()
    return {line["id"]: line for line in lines(texts)}, {line["id"]: decode(line["vector"]) for line in lines(vectors)}


def true_leaf(job):
    """An entry's corpus leaf and its rounded copy, from its text and vector."""
    paths, name = job
    texts, vectors = inputs(*paths)
    return name, corpus_leaf(texts[name]), rounded(vectors[name])


def check(job):
    """Check one certificate and return its pack, index root, size and number of copies."""
    paths, path, copies = job
    texts, vectors = inputs(*paths)
    written = path.read_bytes()
    certificate = json.loads(written)
    header, claim, proof = (certificate[name] for name in ("header", "claim", "proof"))
    pack = path.name.split("-")[0]
    names = sorted((name for name in texts if name.startswith(PACKS[pack])), key=str.encode)
    assert certificate["format"] == "knowledgeops-top-k-certificate/3" and header["format"] == "knowledgeops-exact-pack/0.5"
    assert pack_root(header) == claim["pack_root"] and len(proof) == header["roots"]["entry_count"] == len(names)
    model = model_digest(header["model"])

    hashed = lambda v: hash_domain("knowledgeops:vector-bytes:v1", b"".join(little(x, 4) for x in v)).hex()
    query, = (v for name, v in vectors.items() if name.startswith("query/") and hashed(v) == claim["query_vector_sha256"])
    order = sorted((-Fraction(signed_square(dot(vectors[n], query)), dot(vectors[n], vectors[n])), n.encode()) for n in names)
    assert [n.decode() for _, n in order[: claim["k"]]] == [hit["id"] for hit in claim["hits"]]
    for hit in claim["hits"]:
        vector, score = vectors[hit["id"]], hit["score"]
        true = dot(vector, query), dot(vector, vector), dot(query, query)
        assert tuple(int(score[name]) for name in ("dot", "entry_norm_squared", "query_norm_squared")) == true
    kth = Fraction(signed_square(int(score["dot"])), int(score["entry_norm_squared"]))
    assert claim["ties_beyond_k"] == sum(-cosine == kth for cosine, _ in order[claim["k"] :])

    leaves, number_of_copies, returned = [], 0, set()
    for name, node in zip(names, proof):
        (kind, shown), = node.items()
        vector = vectors[name]
        true_entry_leaf = entry_leaf(name, copies[name][0], vector, model)
        if kind == "rounded":
            stated_leaf, norm, product = bytes.fromhex(shown[0]), int(shown[1]), int(shown[2])
            code = unpack_code(shown[3], len(query))
            c, p = dot(code, code), dot(code, query)
            bound = product * p + root_up(norm * c - product**2) * root_up(dot(query, query) * c - p**2)
            assert c * dot(vector, query) <= bound and Fraction(signed_square(bound), c * c * norm) < kth
            assert stated_leaf == true_entry_leaf and (code, norm, product) == copies[name][1]
            leaves.append(index_leaf(stated_leaf, code, norm, product))
            number_of_copies += 1
        else:
            corpus = corpus_leaf(shown) if kind == "hit" else bytes.fromhex(shown["corpus_leaf"])
            stated = unpack_vector(shown["vector"], len(query))
            assert shown["id"] == name and stated == vector
            leaves.append(index_leaf(entry_leaf(name, corpus, stated, model), *copies[name][1]))
            if kind == "hit":
                returned.add(name)
    assert returned == {hit["id"] for hit in claim["hits"]}
    root = merkle_root(leaves).hex()
    assert root == header["roots"]["index_root"]
    return pack, root, len(written), number_of_copies


def main():
    *paths, folder = sys.argv[1:]
    files = sorted(Path(folder).glob("*.json"))
    assert files, "no certificates"
    with ProcessPoolExecutor() as pool:
        texts, _ = inputs(*paths)
        copies = {name: rest for name, *rest in pool.map(true_leaf, [(tuple(paths), name) for name in texts], chunksize=16)}
        results = list(pool.map(check, [(tuple(paths), file, copies) for file in files]))
    for pack in PACKS:
        found = [result[1:] for result in results if result[0] == pack]
        assert len({root for root, *_ in found}) == 1
        sizes = sorted(size for _, size, _ in found)
        print(f"{pack}: {len(found)} certificates hold, {sizes[0]:,} to {sizes[-1]:,} bytes, {sum(n for *_, n in found):,} copies")


if __name__ == "__main__":
    main()
