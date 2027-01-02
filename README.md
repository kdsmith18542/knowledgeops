# KnowledgeOps

[![CI](https://github.com/kdsmith18542/knowledgeops/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/kdsmith18542/knowledgeops/actions/workflows/ci.yml)
[![License: Apache 2.0](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.88%2B-orange)](https://www.rust-lang.org/)

KnowledgeOps is building **Exact Retrieval Certificates** for portable retrieval
packs: exact integer semantic vectors, Merkle commitments, exact retrieval
verification and audits that recompute embeddings. See [docs/design.md](docs/design.md)
for the design, prior art and open questions.

This is an early Rust prototype. It is not production-ready. The former
RAG release-check work is kept only in [history](docs/history.md) and Git.

## Status

- **Implemented:** canonical pack format with model binding, corpus/vector/entry
  Merkle roots, an authenticated pruning-index root and one pack root over the whole
  pack; verification and Merkle inclusion proofs against a pack root that the checker
  supplies; publisher signatures over the pack root with Ed25519 and ML-DSA-65
  together; top-k by cosine similarity, decided exactly with integers, with
  deterministic tie-break; `verify`, `verify-retrieval`, `audit` and
  `audit-retrieval`, which check hashes, proofs and ranking; compact exact top-k
  certificates (`certify` and `verify-certificate`) verified without the pack; and
  `import-dotproof` for DotProof's base64 little-endian int32 JSONL output. Pack files
  store vectors as packed strings.
- **Recomputed audits:** `audit-start` picks entries at random and writes their texts for
  DotProof, and `audit-finish` compares the recomputed vectors with the pack exactly
  (`src/recompute.rs`).
- **Real fixture:** `examples/quiltmesh-pack.json` is a 4-snippet pack built
  with DotProof exact Qwen3-Embedding-0.6B vectors (model/config/tokenizer SHA-256
  pinned); see `examples/quiltmesh-query.json` and `examples/quiltmesh-claimed.json`.
  A recomputed audit found all four vectors equal to DotProof's output, bit for bit. The
  query is stored as a vector only, without its text, so it has not been recomputed.
- **Bounds helpers:** `bounds` command/library for random-leaf detection probability
  and required sample sizes (`src/bounds.rs`).
- **Margins and audit plans:** `margin` computes the exact top-k boundary margin, and
  `audit-plan` previews the returned, boundary and random parts of a search audit
  (`src/policy.rs`).
- **Browser checker:** one HTML file that checks packs, signatures, certificates and search
  results without an installation. [Open the checker](https://kdsmith18542.github.io/knowledgeops/)
  or see [Checking in a browser](#checking-in-a-browser).
- **Benchmark:** certificates measured on 1,069 real texts with DotProof vectors. They save
  little there; see [Certificates on real texts](benchmarks/real-texts/README.md).
- **Next:** smaller certificates for real texts, QuiltMesh lease integration and benchmarks against
  other projects.
- DotProof is the pinned exact-embedding backend; it is not rewritten here.
- Samay is a separate project and is not part of this repository.

## Try it

Requires Rust 1.88+ (developed with Rust 1.100).

```sh
cargo test --locked
cargo run --quiet -- build \
  --entries examples/mini-pack-entries.jsonl --out /tmp/pack.json \
  --model-name test-model --dimension 3
ROOT=$(cargo run --quiet -- root --pack /tmp/pack.json)
cargo run --quiet -- verify --pack /tmp/pack.json --root "$ROOT"
cargo run --quiet -- query \
  --pack /tmp/pack.json --root "$ROOT" --query examples/query.json --k 2
cargo run --quiet -- audit --pack /tmp/pack.json --root "$ROOT" --samples 4 --seed 7
cargo run --quiet -- bounds --entries 1000 --corrupted 10 --samples 50 --confidence 0.95
```

The QuiltMesh example is checked against its published pack root:

```sh
ROOT=08918b652c9f1d5f7b858264c51d7f5900a663a4c388bf72c9e366210f4f577d
cargo run --quiet -- verify-retrieval --pack examples/quiltmesh-pack.json --root "$ROOT" \
  --query examples/quiltmesh-query.json --k 3 --claimed examples/quiltmesh-claimed.json
cargo run --quiet -- margin --pack examples/quiltmesh-pack.json --root "$ROOT" \
  --query examples/quiltmesh-query.json --k 3
cargo run --quiet -- audit-plan --pack examples/quiltmesh-pack.json --root "$ROOT" \
  --query examples/quiltmesh-query.json --k 3 --boundary 1 --samples 1 --seed 7
cargo run --quiet -- certify --pack examples/quiltmesh-pack.json --root "$ROOT" \
  --query examples/quiltmesh-query.json --k 3 > /tmp/certificate.json
cargo run --quiet -- verify-certificate --certificate /tmp/certificate.json --root "$ROOT" \
  --query examples/quiltmesh-query.json --k 3
```

### Ranking and scores

Results are ranked by cosine similarity, so a longer vector has no advantage.
Every comparison uses exact integers, and entries with equal cosines are ordered by
id. The pack names this rule as `"ranking": "cosine-exact/1"`, and the pack root
covers it.

`query` prints each score as the three integers that define the cosine:

```json
{"dot": "20736144389870", "entry_norm_squared": "30500715980068", "query_norm_squared": "38312426523373"}
```

The cosine is `dot / sqrt(entry_norm_squared * query_norm_squared)`, here about
0.6066.

The output of `query` is a claim: it names the pack root, the query vector's hash, `k` and
the ranking rule, and lists the id, source and score of every hit. Give it to
`verify-retrieval`, `audit-retrieval` or `audit-finish` as `--claimed`. They compare every
field with the exact result for the root, query and `k` that the checker supplies, and
refuse a claim with a missing or unknown field. [Design](docs/design.md#claimed-results)
defines the format.

`margin` prints the scores on both sides of the top-k boundary and
`margin_at_least`, a lower bound on the cosine gap between them.
[Design](docs/design.md#ranking) defines both.

A pack cannot contain an all-zero vector, and a query cannot be one, because a zero
vector has no cosine.

### Pack roots

`build` prints the pack root: one SHA-256 hash that commits to the format, model
binding, vector encoding, ranking rule, chunking, entry count and every entry. Publish it
somewhere other than the pack file.

`verify`, `query`, `verify-retrieval`, `audit`, `audit-retrieval`, `margin`, `audit-plan`
and `entries` require that root as `--root` and fail if the pack does not match it.
A pack whose contents were changed and whose hashes were rebuilt has a different
root.

`root` prints the root of a pack you already trust, such as one you built. For a
pack received from someone else, get the root from its publisher: a root computed
from the received file does not show who made it.

A signature can take the place of the root; see [Signed packs](#signed-packs).

Packs in formats 0.1, 0.2 and 0.3 are refused. See the [changelog](CHANGELOG.md)
to rebuild one.

### Pack files

`build` writes a pack as one line of JSON with packed vectors. Earlier versions wrote indented
JSON with one number per line, which takes about four times the space. Every command reads both
layouts, and a pack has the same root in both, so roots and signatures stay valid.

`convert` writes an existing pack in the new layout. It keeps the original and never replaces a
file:

```sh
cargo run --quiet -- convert --pack old-pack.json --out pack.json --root "$ROOT"
```

Without `--root` or a signature it checks the pack only against its own hashes, as `root`
does. Older builds of `kops-pack` cannot read the new layout.

`entries` prints the entries of a pack as JSON lines that `build` accepts:

```sh
cargo run --quiet -- entries --pack pack.json --root "$ROOT" > entries.jsonl
```

Check a pack with `verify`. A program that parses the JSON itself reads unchecked data.
[Design](docs/design.md#pack-file) defines the layout.

### Signed packs

A signature lets a checker rely on a publisher's public key instead of a new root for
every pack. Each signature has an Ed25519 half and an ML-DSA-65 half, the
post-quantum signature from FIPS 204, and both must be valid.

The publisher creates a key once, then signs each pack:

```sh
read -rs KOPS_KEY_PASSWORD && export KOPS_KEY_PASSWORD
cargo run --quiet -- keygen --out keys --password-env KOPS_KEY_PASSWORD
cargo run --quiet -- sign --pack /tmp/pack.json --key keys/signing-key.json \
  --password-env KOPS_KEY_PASSWORD --out /tmp/pack.sig.json
```

`--password-env` names the environment variable that holds the password, which keeps
the password out of shell history and process lists. Use a long, random password and
keep a copy somewhere safe: a lost password cannot be recovered.

- `keys/signing-key.json` is the private key, encrypted under the password. On Linux and
  macOS only its owner can read it; on Windows it gets the folder's permissions. Keep it
  out of version control. `keygen --unencrypted` writes it without encryption; `keygen`
  does nothing unless one of the two is chosen.
- `keys/public-key.json` is for checkers. They should get it from the publisher, not
  from the place that supplied the pack or the signature. `keygen` prints its key id,
  which a checker can compare with the `key_id` in the file.

The checker uses the signature and the public key in place of `--root`:

```sh
cargo run --quiet -- verify --pack /tmp/pack.json \
  --signature /tmp/pack.sig.json --trust keys/public-key.json
```

Every command that takes `--root` takes `--signature` with `--trust` instead. If all
three are given, the signature must be valid and must cover that root. `keygen` and
`sign` never replace an existing file.

A valid signature shows that the holder of the private key signed this exact pack. It
does not show that the vectors are the named model's output for the text, that the text
is true or when the pack was signed. [Design](docs/design.md#pack-signatures) defines
the files and the signed bytes.

### Recomputed audits

A root or signature identifies a pack. It does not show that the pack's vectors are what
the named model gives for its texts. To check that, recompute some of them:

```sh
# 1. Pick 20 random entries of a pack you have a root (or signature and key) for.
cargo run --quiet -- audit-start --pack pack.json --root "$ROOT" --samples 20 --out audit

# 2. Embed their texts yourself, in a checkout of DotProof.
dotnet run -c Release --project tools/DotProof.Embed -- \
  --model-dir models/qwen3-embedding-0.6b \
  --texts /path/to/audit/texts.jsonl --out /path/to/audit/vectors.jsonl

# 3. Compare. Every number must be equal; there is no tolerance.
cargo run --quiet -- audit-finish --pack pack.json --root "$ROOT" \
  --challenge audit/challenge.json --vectors audit/vectors.jsonl
```

To audit a search result, add `--query query.json --k 3` to `audit-start`, and
`--query query.json --claimed claimed.json` to `audit-finish`. The audit then recomputes
all returned entries, the two ranked just after them (`--boundary` changes the number) and
`--samples` random others, and checks the claimed ranking. If the query file is
`{"text": "...", "vector": [...]}`, where `text` is exactly what the model was given, including
any instruction prefix, the query's own vector is recomputed too. Otherwise the report says
`"query": "not-recomputed"`.

`audit-finish` prints a report and exits with an error unless its `verdict` is `passed`:

| Verdict | Meaning |
| --- | --- |
| `passed` | every picked entry was recomputed and is equal, and the claimed ranking is right |
| `failed` | a vector differs or the claimed ranking is wrong |
| `incomplete` | an answer is missing, repeated or unexpected, so the audit shows nothing |

**Odds.** `chance_to_catch_one_bad_entry` covers the random picks alone: with `s` picks
from `n` entries it is `s / n` for a single bad entry. 20 picks from 1,000 entries find one
bad entry 2% of the time. For more bad entries use
`bounds --entries n --corrupted m --samples s`.

**Who is trusted.** Run DotProof yourself, or trust whoever runs it: the answers could
otherwise be copied from the pack. Start the audit after you have the root, and let the tool
draw the seed. `--seed` repeats an earlier audit's picks and is useful for tests; it gives no
protection against a maker who knew or guessed it, so the report then states no odds.

`audit-start` refuses a pack whose model hashes, arithmetic, activation bits or dimension
are not those of `DotProof.Embed`. [Development](docs/development.md#recomputing-with-dotproof)
says how to set up DotProof, and [Design](docs/design.md#recomputed-audits) defines the
files and the picks.

### Compact top-k certificates

`certify` writes a certificate that proves a `query` result is the exact top-`k`
for a trusted pack root without sending the whole pack. `verify-certificate` checks
it with only the certificate, the query, `k` and the publisher's root or signature:

```sh
cargo run --quiet -- certify --pack examples/quiltmesh-pack.json --root "$ROOT" \
  --query examples/quiltmesh-query.json --k 3 > /tmp/certificate.json
cargo run --quiet -- verify-certificate --certificate /tmp/certificate.json --root "$ROOT" \
  --query examples/quiltmesh-query.json --k 3
```

The certificate holds the pack header, the claimed result and a proof over the pack's
index. The proof has the returned entries with their text, the id and vector of other
entries that are checked one by one, and pruned subtrees. A pruned subtree has a bounding
box and norm bounds, and its exact upper bound on the cosine must be strictly below the
k-th score. The checker recomputes everything else from these parts, compares the result
with the index root under the trusted pack root, and checks every field of the claim and
that every entry is accounted for.

The output is one line of JSON with packed vectors:

| Pack | Vectors | Pack file | Certificate |
| --- | --- | --- | --- |
| QuiltMesh example, 4 entries, `k` = 3 | 1,024 numbers | 16,283 bytes | 16,924 bytes |
| Rust error explanations, 518 entries, `k` = 5 | 1,024 numbers | 2.35 MB | 1.93 MB |
| Health answers on 48 topics, 551 entries, `k` = 5 | 1,024 numbers | 2.43 MB | 2.03 MB |
| Synthetic, 2,000 entries in 20 tight topics, `k` = 5 | 1,024 numbers | 8.28 MB | 0.80 MB |
| Synthetic, 1,000 loosely related entries, `k` = 5 | 1,024 numbers | 4.14 MB | 3.67 MB |

The Rust and health rows are real texts, with the median certificate over 24 queries each. Their
certificates hold about as many vectors as the pack, and are smaller only because they
leave out most texts, which saves under a fifth. Pruning saves much only when topics are
far tighter than in these texts, as in the synthetic pack with 20 topics.
[Certificates on real texts](benchmarks/real-texts/README.md) has all sizes and times. When most
entries of a small pack are returned, as in the QuiltMesh example, the certificate is larger than
the pack.

A certificate does not show that the vectors are the model's output; use a
[recomputed audit](#recomputed-audits) for that. It trusts the index bounds under the pack
root; `verify` recomputes the index from the full pack and rejects a mismatch. See
[Design](docs/design.md#compact-top-k-certificates).

### Checking in a browser

**[Open the checker](https://kdsmith18542.github.io/knowledgeops/)** to run `verify`,
`verify-certificate` and `verify-retrieval` in a browser. It is the same Rust code, compiled to
WebAssembly, in one HTML file. The online copy is published by hand, so it can be older than
`main`.

To build the page from `web/` yourself, use Python 3 and [rustup](https://rustup.rs/), which
installs the compiler version that it needs:

```sh
python3 web/build.py
```

Open `target/checker.html` in a browser. On a phone, or if the browser does not open local
pages, serve the folder and open <http://localhost:8000/checker.html>:

```sh
python3 -m http.server --directory target
```

Each run of the `ci` workflow also keeps the built page as `checker`.

Choose the files, then enter the pack root or choose the publisher's public key with the
signature. Without one of the two the page checks nothing. Both halves of a signature must be
valid, as on the command line. The page says beside each answer what it does and does not
show.

The files are not uploaded: a content security policy blocks every connection from the page. It
works only in its own tab, not inside another page.
Files over 100 MB, and files that need more than 1 GB of memory to check, are refused. Use the
command line for those. The page cannot make keys, signatures, packs or certificates, or audit
a pack.

Someone who changes the page can change its answers, so build it yourself or get it from a
source you trust. [Development](docs/development.md#checking-a-published-copy) describes how to check
the online copy.

### Importing vectors

Existing DotProof embedding JSONL + text JSONL can be joined with:

```sh
cargo run --quiet -- import-dotproof --vectors dotproof.jsonl --texts texts.jsonl --out entries.jsonl
```

Entry input is one JSON object per line:

```json
{"id":"a","source":"docs/a.md","text":"alpha","vector":[2,0,0]}
```

Vectors are exact integers (the `import-dotproof` adapter consumes DotProof
base64 little-endian int32 Q16.16 vector JSONL). Pack manifests bind the
model/tokenizer/config hashes passed on `build`. Each one is a SHA-256 hash of 64
hexadecimal digits; a hash that is left out is recorded as `unspecified`.

A pack needs at least one entry, and every entry needs its own non-empty id. `build` puts
entries in id order, and `verify` refuses a pack that breaks any of these rules.

## Documentation

- [Design](docs/design.md) — Exact Retrieval Certificates, prior art and roadmap
- [Development](docs/development.md) — layout, build/test, real fixture and repository workflow
- [History](docs/history.md) — what the former release-check work found and where it lives in Git
- [Changelog](CHANGELOG.md)
- [Security](SECURITY.md)

## Limitations

- This is an early prototype; no production security guarantee is claimed.
- A pack root or signature is only as trustworthy as the channel that supplied the root
  or the public key.
- There is no key rotation or revocation. The ML-DSA-65 library has not been
  independently audited; see [Security](SECURITY.md#known-limits).
- The real fixture in `examples/` is 4 snippets; full-paper audits and benchmarks against Amber,
  securagenai and ultrafine are still to do.
- KnowledgeOps does not run the embedding model. A recomputed audit is only as
  trustworthy as whoever ran DotProof, and it shows nothing about entries it did not pick.
- `audit` and `audit-retrieval` check hashes, not embeddings.
- A compact certificate relies on the pruning-index bounds committed by the trusted pack
  root and does not recompute embeddings. Its size depends on how much of the index can be
  pruned. On the real texts measured so far it holds nearly as many vectors as the pack.
- QuiltMesh lease integration and MCP packaging are not implemented.

## License

[Apache License 2.0](LICENSE).
