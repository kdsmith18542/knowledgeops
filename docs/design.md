# Exact Retrieval Certificates — design

Status: **active direction**, started 2027-01-01. The former RAG release-check
specification pack and trials are historical; see [history](history.md).

## Problem

A signed retrieval pack proves who published its files, not that its stored
vectors are the honest output of the named embedding model on the stored text,
nor that a returned ranking is the exact top-k. Approximate indexes and floating-point
pipelines also drift across CPUs, thread counts and batch sizes.

Existing work covers pieces:

- **Amber** provides portable artifacts, Merkle commitments and a random-leaf
  sampling bound, but its semantic embedder uses a tolerance because float
  inference is not reproducible, and random leaf sampling is blind to a single
  forged leaf.
- **Signed but Steerable** (arXiv 2611.06498) measures tolerance attacks and
  proposes code-level verification; exact cross-architecture semantic
  embeddings are a separate problem.
- **V3DB / VISTA / VIDA** verify ANN execution with ZK/authenticated structures
  over supplied vectors, not that the text-to-vector computation was faithful.
- **Knolo** provides deterministic, vectorless knowledge images and receipts.
- **ultrafine** provides deterministic exact vector search, with the embedding
  model outside its guarantee.

## Direction

Build an open protocol and Rust tooling for **exact retrieval certificates**:

1. **τ = 0 semantic binding.** A pack manifest commits canonical chunks, exact
   integer vectors, and the named model/tokenizer/config hashes. Exact
   bit-reproducible vectors (DotProof's integer Qwen3-Embedding backend) replace
   tolerance checks.
2. **Retrieval correctness relative to the committed pack.** Exact cosine
   ranking with integers, deterministic tie-breaking and verifiable top-k results. Returned
   passages and boundary candidates are checked against the committed vectors;
   compact authenticated indexing/pruning certificates are a design goal.
3. **Recomputed audits.** Random-leaf sampling (attributed to prior work)
   plus recomputation of the returned top-k and the passages just outside it, with
   picks drawn by the verifier. See [Recomputed audits](#recomputed-audits).
4. **First integration:** QuiltMesh donor embedding spot checks, replacing the
   current 0.999 cosine tolerance with exact verification on sampled leases.

DotProof is used as the pinned exact-embedding backend; it is not rewritten
here. Samay is a separate project and not part of this design.

## Pack prototype (format 0.4)

Source: root Rust crate `knowledgeops-pack`, binary `kops-pack`.

Implemented:

- canonical pack with model binding, per-entry text/vector/leaf SHA-256 hashes, corpus,
  vector and entry Merkle roots and an authenticated pruning-index root;
- a compact JSON [pack file](#pack-file) with packed vectors;
- one pack root over the whole pack, supplied by the checker (see
  [Pack root](#pack-root));
- detached publisher signatures over the pack root (see
  [Pack signatures](#pack-signatures));
- Merkle inclusion proofs that verify against the pack root from the pack header,
  one entry and its proof;
- exact cosine top-k with deterministic id tie-break and tie count (see
  [Ranking](#ranking));
- `verify` (detects tampered text, vectors, ids and roots, packs that do not match the
  trusted root, and packs that break the [pack rules](#pack-rules));
- `verify-retrieval` (checks every field of a [claimed result](#claimed-results) against
  exact recomputation from the pack);
- `audit` (hashes and Merkle proofs of sampled entries) and `audit-retrieval`
  (returned proofs + exact ranking + leaf samples), which do not recompute vectors;
- `audit-start` and `audit-finish`, which compare vectors recomputed by DotProof with
  the pack (see [Recomputed audits](#recomputed-audits));
- `import-dotproof` adapter (joins DotProof base64 little-endian int32 vector
  JSONL with text JSONL into pack entries);
- real 4-snippet QuiltMesh pack with DotProof exact Qwen3-Embedding-0.6B vectors
  (`examples/quiltmesh-pack.json`, model/config/tokenizer hashes pinned);
- `bounds` helpers for random-leaf detection probability and required sample
  sizes (`src/bounds.rs`);
- `margin` and `audit-plan` helpers for exact top-k boundary margins and
  returned/boundary/sampled audit target selection (`src/policy.rs`);
- compact exact top-k certificates with authenticated pruning bounds
  (`certify`, `verify-certificate`, `src/index.rs`, `src/packed.rs`,
  `src/certificate.rs`);
- a page that runs the checks in a browser (see [Browser checker](#browser-checker));
- `convert` and `entries`, which move a pack to the packed file layout and print its entries.

Not yet implemented:

- certificates that are much smaller than the pack on real texts (see **Size** under
  [Compact top-k certificates](#compact-top-k-certificates));
- QuiltMesh lease integration and benchmarks against Amber, securagenai and
  ultrafine;
- MCP packaging.

## Pack rules

`build` and verification enforce the same rules:

- a pack has at least one entry;
- every id is non-empty and unique, and entries are in ascending byte order of their ids;
- every vector has the model's dimension and is not all zeros;
- the weights, config and tokenizer hashes are each 64 lowercase hexadecimal digits, or
  `unspecified` if the maker does not state them. `build` also accepts uppercase digits and
  writes them in lowercase.

An inclusion proof covers one entry, so `verify_leaf_proof` cannot check the order or
uniqueness of ids.

## Pack root

The pack root is the domain-separated, length-prefixed SHA-256 hash
(`hash_domain` in `src/merkle.rs`) under `knowledgeops:pack-root:v2` of, in order:

1. `format` (UTF-8);
2. the model binding digest (32 bytes), which covers the model name, weights,
   config and tokenizer hashes, arithmetic, activation bits and dimension;
3. `vector_encoding` (UTF-8);
4. `ranking` (UTF-8);
5. `chunking` (UTF-8);
6. `entry_count` (unsigned 64-bit little-endian);
7. `corpus_root`, `vector_root`, `leaf_root` and `index_root`, each as its
   64-character lowercase hexadecimal string.

**Trust.** The checker supplies the root from a source other than the pack. The
root is not stored in the pack file. Library functions that verify take it as a
`TrustedRoot`, and every CLI command that checks a pack or a retrieval requires
`--root` or a signature with the publisher's public key. `check_consistency` and the `root` command compare a pack only with its
own hashes; they detect damage, not replacement.

**Library functions that only compute.** `exact_top_k_with_ties`,
`retrieval_margin` and `plan_retrieval_audit` do not authenticate the pack they
are given. Call `verify_pack` first for a pack from someone else.

**Entry count.** Merkle trees are padded to a power of two, so a Merkle root alone
does not fix the number of entries. Inclusion proofs take the count from the
header after the header has been checked against the trusted root.

**Versions.** The format string is part of the root. Format 0.1 had no pack root,
format 0.2 had no `ranking` field and ranked by the raw dot product, and format 0.3
had no authenticated pruning-index root. Packs in all older formats are refused and
must be rebuilt from their entries. Merkle roots do not change between 0.2 and 0.3;
0.4 adds `index_root` and changes the pack root.

## Pack file

Source: `src/pack_file.rs`. The file layout is separate from the pack format. It is not part of
the pack root, so the same pack has the same root and signatures in every layout.

**Packed layout.** `build` and `convert` write one JSON object on one line:

| Field | Contents |
| --- | --- |
| `format` | `knowledgeops-pack-file/1` |
| `header` | the fields under the [pack root](#pack-root): `format`, `model`, `vector_encoding`, `ranking`, `chunking` and `roots` |
| `entries` | the `id`, `source`, `text` and `vector` of each entry |

`vector` is a string in the encoding of [packed integers](#compact-top-k-certificates), with
the model dimension in `header` as its length. Each vector has one encoding, and any other is
refused. An entry's `text_sha256`, `vector_sha256` and `leaf_sha256` are left out, because they
follow from its content, and are computed on reading.

**Indented layout.** Earlier versions wrote the whole pack as indented JSON, with the vector as a
list of numbers and the three hashes beside each entry. Its `format` is the pack format. It is
still read, and no longer written.

**Reading.** Missing, unknown and repeated fields, other layouts, a vector of zeros and trailing
data are refused. Only `ranking` may be missing, and verification then refuses the pack. A pack that was read is not verified: the header is taken from the file as it
stands, and verification compares its roots with the entries and its pack root with the trusted
root. A changed entry still contradicts the roots in the header, so `root`, `sign` and `convert`
find damage without a trusted root. What the three hashes added was naming the damaged entry.

**Writing.** A pack with an entry that does not match its hashes or the model dimension is not
written, since the packed layout could not show the difference.

## Pack signatures

A signature is a separate file over the 32-byte pack root, so signing does not change the
pack. Source: `src/signing.rs`.

**Keys.** A signing key is an Ed25519 key (RFC 8032) and an ML-DSA-65 key (FIPS 204) that
are always used together. The key id is `hash_domain` under `knowledgeops:key-id:v1` of the
32-byte Ed25519 public key and the 1952-byte ML-DSA-65 public key.

**Signed message.** Both halves sign the same bytes:

1. `knowledgeops:pack-signature:v1` (UTF-8), followed by one zero byte;
2. the signer's key id (32 bytes);
3. the pack root (32 bytes).

ML-DSA-65 is used in its pure mode with `knowledgeops:pack-signature:v1` as the context
string and hedged signing. The purpose string keeps a pack signature from being accepted
as any other kind of statement, and a new kind of statement needs its own string. The key
id binds each half to both public keys.

**Files.** Each is one JSON object. Hashes are 64 hexadecimal digits, and keys, seeds and
signatures are standard base64 with padding.

| `format` | Other fields |
| --- | --- |
| `knowledgeops-signing-key/1` | `key_id`, `ed25519_seed` (32 bytes), `ml_dsa_65_seed` (32 bytes) |
| `knowledgeops-encrypted-signing-key/1` | `key_id`, `kdf`, `salt` (32 bytes), `cipher`, `nonce` (12 bytes), `ciphertext` (80 bytes) |
| `knowledgeops-public-key/1` | `key_id`, `ed25519` (32 bytes), `ml_dsa_65` (1952 bytes) |
| `knowledgeops-pack-signature/1` | `key_id`, `pack_root`, `ed25519` (64 bytes), `ml_dsa_65` (3309 bytes) |

Missing, unknown and repeated fields, other formats, wrong lengths and trailing data are
refused, and so is a key file whose `key_id` does not match its keys.

**Encrypted private keys.** The password's UTF-8 bytes and a random salt go through Argon2id
(RFC 9106, version 19) with 64 MiB of memory, 3 passes and 4 lanes, which gives a 32-byte
AES-256-GCM key. The plaintext is the Ed25519 seed followed by the ML-DSA-65 seed, and
`ciphertext` ends with the 16-byte tag. The associated data is the `format` string, one
zero byte and the 32-byte key id. Each file has a fresh salt and nonce.

`kdf` is always `argon2id-v19-m65536-t3-p4` and `cipher` is always `aes-256-gcm`. They are
fixed by the format, and a file that names anything else is refused, so an edited file can
neither weaken the derivation nor exhaust memory or time. Different settings need a new
format version. These are the RFC 9106 settings for systems with limited memory. Argon2id
makes each password guess need that memory, which limits guessing on GPUs; PBKDF2 does not.

A plain key file and an encrypted one have different formats. A password given for a plain
key is refused, and so is an encrypted key without a password.

**Verification.** The checker supplies the public key; a signature file holds only the key
id. `PackSignature::verify` requires the trusted key id, a strictly valid Ed25519 signature
and a valid ML-DSA-65 signature, and returns the signed root as a `TrustedRoot`. The pack is
then checked against that root like any other.

**What it proves.** The holder of the private key signed this pack root. It does not prove
that the vectors are the named model's output, and it carries no date or version order.

**Libraries.** `ed25519-dalek` and the RustCrypto `ml-dsa`, `argon2` and `aes-gcm` crates. All
are Rust without a C toolchain, and verification builds for `wasm32-unknown-unknown`. Key generation and signing
need the operating system's random source and are left out of that build. `ml-dsa` is tested
against the NIST ACVP and Wycheproof vectors but has not been independently audited.

**Not included.** Key rotation, revocation and signing dates.

## Ranking

The rule is named `cosine-exact/1`: cosine similarity in descending order, then entry
id in ascending order of its UTF-8 bytes. Embedding vectors can differ in length, and
a raw dot product favors longer ones.

**Where it is recorded.** The pack header names the rule in `ranking`, and the pack
root covers it, so a checker who has the root also knows how results must be ranked.
A claimed result names it too, and a claim that names another rule is refused.

**Score.** The square root in a cosine is usually irrational, so a score is the three
integers that define it, each written in JSON as a decimal string:

- `dot`, the dot product of the entry and query vectors;
- `entry_norm_squared`, the sum of the squares of the entry vector;
- `query_norm_squared`, the sum of the squares of the query vector.

The cosine is `dot / sqrt(entry_norm_squared * query_norm_squared)`. A checker
recomputes the integers from the two vectors and compares them exactly.

**Comparison.** The query length is the same for every entry and cancels. Cosines with
different signs are ordered by sign. For entries `a` and `b` with the same sign,
compare `a.dot² * b.entry_norm_squared` with `b.dot² * a.entry_norm_squared`, and
reverse the result when both are negative. Equality is a true tie.

**Number sizes.** A product of two 32-bit values is at most 2^62 in magnitude. With `d`
dimensions each score integer is at most `d * 2^62`, and each side of a comparison is
at most `d³ * 2^186`. That passes 2^127 even in one dimension. Comparisons use 384-bit
integers, which are large enough for any vector length below 2^64.

**Margin.** The exact margin is the gap between the cosines of `kth_score` and
`best_excluded_score`. `margin_at_least` is a lower bound on it in units of 10^-12: the
k-th cosine rounded down, minus the best excluded cosine rounded up, and never below
zero. The exact margin is less than 2 * 10^-12 above the bound. A bound of zero means
a tie or a very small gap; `ties_beyond_k` tells them apart.

**Zero vectors.** A zero vector has no direction and no cosine. `build` refuses an
all-zero entry, verification refuses a pack that contains one, and ranking refuses an
all-zero query.

## Claimed results

`query` writes a claim, and a checker compares it with the exact result. It is one JSON
object; missing and unknown fields and other formats are refused.

| Field | Contents |
| --- | --- |
| `format` | `knowledgeops-retrieval-claim/1` |
| `pack_root` | the root of the searched pack, 64 hexadecimal digits |
| `query_vector_sha256` | `hash_domain` under `knowledgeops:vector-bytes:v1` of the query vector as little-endian int32, the same as an entry's `vector_sha256` |
| `k` | how many results were asked for |
| `ranking` | `cosine-exact/1` |
| `hits` | `id`, `source` and `score` of each result, in ranking order |
| `ties_beyond_k` | how many entries outside the hits have the same cosine as the last one |

The checker supplies the pack root, the query and `k`. Every field of the claim must equal
what the checker computes from them, so a claim for another pack, query or `k` is refused
even when its hits would be the same. A claim is not signed and does not show who made it.

## Recomputed audits

Source: `src/recompute.rs`. The checker picks entries, DotProof embeds their texts, and the
results are compared with the pack.

**Exchange through files.** `audit-start` writes `challenge.json` and `texts.jsonl`,
`DotProof.Embed` turns the texts into vectors, and `audit-finish` compares them.
KnowledgeOps never starts another program, and the two steps can run on different machines.
`texts.jsonl` has one object per line with `id` and `text`; the answers are
`DotProof.Embed`'s own output, `id`, `tokens` and `vector`.

**Challenge.** One JSON object; missing and unknown fields are refused.

| Field | Contents |
| --- | --- |
| `format` | `knowledgeops-audit-challenge/1` |
| `pack_root` | the trusted root, 64 hexadecimal digits |
| `seed` | 32 bytes, 64 hexadecimal digits |
| `seed_source` | `system`, drawn from the operating system for this audit, or `supplied` |
| `samples` | how many random entries were asked for |
| `search` | `null`, or `query_sha256`, `k` and `boundary` |

`query_sha256` is `hash_domain` under `knowledgeops:audit-query:v1` of the query vector as
little-endian int32, followed by the query text in UTF-8 if there is one.

**Picks.** For a search, the exact top `k` and the next `boundary` entries are always
picked. Every other entry is a candidate for the random part. A candidate's rank is
`hash_domain` under `knowledgeops:audit-pick:v1` of the seed (32 bytes), the pack root (32
bytes) and the entry's position in the pack (unsigned 64-bit little-endian). The `samples`
candidates with the smallest hashes are picked, so under a random seed every set of that
size is equally likely. `audit-finish` derives the picks again and takes nothing about them
from the challenge except these inputs. The report contains the challenge, so a third party
with the pack, and the query for a search, can replay them.

**Unpredictability.** The maker fixes every vector when the root is published. A seed drawn
afterwards is unknown to the maker, so the choice of which entry to falsify cannot depend
on it. A seed known in advance lets the maker falsify entries that will not be picked. The
report shows which seed was used and not when or how it was drawn: a third party who does
not trust the checker should run a new audit.

**Binding.** The pack is verified against the trusted root, which covers the texts, the
vectors and the model hashes. The pack must name exactly the weights, config and tokenizer
hashes, arithmetic, activation bits and dimension that `DotProof.Embed` uses; it checks its
model files against the same hashes. The model's `name` is a label and is not compared.
Each exchange id starts with 16 hexadecimal digits of a hash of the pack root, model
binding, seed, sample count and search, so answers to another challenge do not match.

**Verdict.** `passed` needs exactly one answer for every pick, each equal to the stored
vector in all 1,024 integers, and for a search also the right claimed ranking. Any different
vector or a wrong ranking is `failed`. Missing, repeated or unexpected answers without a
difference are `incomplete`. A challenge that picks nothing is refused.

**Query.** A wrong query vector changes which entries are returned. When the query file has
the text, its vector is recomputed like an entry's. Without it the vector is taken as given
and the report says so.

**Detection.** Let `m` of the `n` candidates have wrong vectors and let `s` be picked. The
chance that the random part finds at least one is `1 - C(n-m, s) / C(n, s)`, which is `s / n`
for `m = 1`. The report gives the value for `m = 1`, and `bounds` gives the others. The
formula assumes a random seed drawn after the pack was fixed and a single audit; a checker
who repeats audits and shows one of them breaks the second assumption. The returned and
boundary entries are not counted, because they are found with certainty and say nothing
about the rest.

A falsified entry that is returned is always found. One that is moved out of the results is
found only if it stays within `boundary` places of them or is picked at random.

**The margin plays no part in the picks.** A small margin means that a small error could
change the result, but a maker can change a vector by any amount, so the margin does not
show where a falsified entry is. `margin` and `audit-plan` report it for information.

**What a pass does not show.**

- That DotProof produced the answers. Whoever supplies them could copy the vectors from the
  pack, so the checker has to run DotProof or trust whoever did.
- That entries outside the picks are right.
- Anything about text past DotProof's limit of 2,048 tokens, which has no effect on the
  vector. `texts_at_token_limit` lists entries that reach it.
- That texts are true, complete or well chosen, or that the named model is a good one.

## Compact top-k certificates

Source: `src/index.rs`, `src/packed.rs` and `src/certificate.rs`. A certificate proves
that a claimed ranking is the exact top-k for a trusted pack root and query without supplying every
entry. It uses authenticated bounds committed by the pack root.

**Index.** Format 0.4 adds `index_root` to the pack header and root. It is the root
of a deterministic binary spatial tree over the entries. Leaves commit one entry's
entry-leaf hash and vector bounds; internal nodes commit their two child hashes,
entry count, smallest id, coordinate-wise `min`/`max` of every vector below them,
and bounds on the squared Euclidean norm (`min_norm_squared` to
`max_norm_squared`). Splits choose the coordinate with the largest spread and divide
at the median, with id as the tie-break, so the tree is deterministic and groups
similar vectors.

**Node hash.** Leaves and internal nodes use
`hash_domain` under `knowledgeops:index-leaf:v1` and
`knowledgeops:index-node:v1`. The node fields are length-prefixed; fields are the
entry leaf or child hashes, count, `min_id`, both norm bounds, and the encoded
minimum and maximum vectors.

**Bound.** For a query `q`, a node's box gives an exact upper bound on each entry's
dot product with `q`: for each coordinate take the maximum if `q_j >= 0`, otherwise
the minimum, and sum. If that dot bound is positive, divide by the square root of
`min_norm_squared`; if negative, by the square root of `max_norm_squared`. The query
norm cancels when comparing with the k-th score. Both sides are compared by squaring
as exact 384-bit integers. A node can be pruned only when this bound is **strictly**
below the k-th cosine, so ties at the boundary must be shown and their ids checked.

**Certificate.** One JSON object (`knowledgeops-top-k-certificate/2`) holds the pack
header, the [claimed result](#claimed-results) (`knowledgeops-retrieval-claim/1`) and a
proof tree. Each node of the tree is an object with one field:

| Node | Contents |
| --- | --- |
| `branch` | its two child nodes, and nothing else |
| `hit` | a returned entry: `id`, `source`, `text` and `vector` |
| `entry` | one other entry: `id`, `vector` and `corpus_leaf`, the hash of its id, source and text |
| `pruned` | a subtree of two or more entries: the child hashes `left` and `right`, `count`, `min_id`, both norm bounds, and the box as `min` and `span` (`max - min`) |

The certificate leaves out everything that the checker can derive: the hashes, bounds and
counts of branches, and the hashes and norms of entries.

**Packed integers.** `vector`, `min` and `span` are base64 strings (`src/packed.rs`). The
first byte is the width `w` of the largest integer in bits, and each integer follows in
`w` bits, least significant bit first. Signed integers are first mapped from
`0, -1, 1, -2, ...` to `0, 1, 2, 3, ...`. The number of integers is the model dimension in
the authenticated header. Each vector has one encoding, and any other is refused. A number
in a Qwen3-Embedding-0.6B vector takes fewer than four characters.

**Verification.** The checker:

1. checks the header against the trusted root, and the claim's root, query hash, `k` and
   ranking;
2. rebuilds every index node from the leaves of the proof up, and requires the hash at the
   top to equal `index_root`, so no part of the proof can be changed, moved, left out or
   repeated;
3. requires the count at the top to equal `entry_count`;
4. checks every hit's id, source and exact score against its entry, and the order of the
   hits;
5. computes the exact score of every other single entry, requires it to rank after the
   k-th hit, and compares the number of equal scores with `ties_beyond_k`;
6. requires the bound of every pruned subtree to be strictly below the k-th score.

It needs no pack file. Format 1 certificates are refused; make them again with `certify`.

**Size.** Each returned or other single entry costs one vector and each pruned subtree
costs two. Distinct topics let whole subtrees be pruned. Bounding boxes are
loose in many dimensions, so for loosely related texts almost nothing larger than a pair
can be pruned, and the certificate holds about as many vectors as the pack. It is then
smaller than the pack file only through omitted texts. The header and claim take about 1 KB,
so the certificate for a small pack with short texts can be larger than the pack. The
README lists [measured sizes](../README.md#compact-top-k-certificates).

On [real texts](../benchmarks/real-texts/README.md) the median certificate at `k` = 5 takes 81% to
87% of the space of the pack file, for one subject and for distinct topics alike. Most
subtrees that can be pruned there are pairs, which save nothing. Bounds on single
entries, such as a committed rounded copy of each vector with its rounding error, could save more. They
would need a new pack format.

**Trust and limits.** `verify` recomputes the index root from the full entries and
rejects a mismatch, so a full pack check verifies the index construction. A compact
certificate checker has only the committed bounds from the trusted pack root: it
checks that the proof uses those bounds correctly but cannot recompute the bounds
without the entries. It proves retrieval correctness relative to the committed pack
vectors, not that those vectors match the named embedding model (use
[recomputed audits](#recomputed-audits) for that) or that the text is true. This is
an authenticated-search/pruning construction related to authenticated nearest-neighbor
work (V3DB, VISTA, VIDA) and `ultrafine`'s deterministic exact-search pruning; it is
not claimed as a new generic authenticated-NN primitive.

## Browser checker

Source: `web/`. The page runs `verify`, `verify-certificate` and `verify-retrieval`.

**One implementation.** `web/src/lib.rs` passes the bytes of the chosen files to the functions
that the command line uses, and returns their answer with the facts to show. The page's script
decides nothing about a file. A pass needs a report that says so, and a check that stops early,
for example from lack of memory, is shown as not verified. Key generation and signing are not in
the WebAssembly module.

**One file.** `web/build.py` puts the page, its script and the module into one HTML file. It
works from a web server or a local folder, and one hash identifies it.

**Isolation.** The content security policy allows the page's own script and style by hash, and
workers that the page creates. Everything else is blocked, including all connections, images,
frames and form targets. Each check runs in a new worker with at most 1 GiB of memory, so a
hostile file cannot freeze the page or affect a later check, and the user can stop it.

**Untrusted text.** Texts, ids and error messages are inserted as text, never as markup.
Control characters and characters that change the direction of text are shown as codes. Long
values and lists are cut, with a note of how much is missing.

**Answers.** An answer belongs to the inputs that were checked, and changing any of them removes
it. The page does not compute a root for a pack that comes without one, since that root would
match any pack.

**Other sites.** A site that shows the page inside its own could cover or relabel parts of it. It
could not read the files or the answer. The page hides its form when it is not in its own tab.

**Trust.** The page is as trustworthy as its source. Whoever serves it can replace it, and it
cannot show its own authenticity. [Development](development.md#checking-a-published-copy) explains
how to compare a published copy with the source.

**WebAssembly limits.** Counts and sizes are 32-bit there. A file or `k` with a number of 2^32 or
more is refused by the page, even where the command line accepts it.

## Quick start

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
cargo run --quiet -- certify --pack /tmp/pack.json --root "$ROOT" \
  --query examples/query.json --k 2 > /tmp/certificate.json
cargo run --quiet -- verify-certificate --certificate /tmp/certificate.json \
  --root "$ROOT" --query examples/query.json --k 2
```

## Non-goals

- Generic chatbot, vector database, agent framework or memory server.
- Rewriting DotProof's exact inference engine.
- Claiming the Merkle tree or random-leaf sampling bound as novel.
- Claiming semantic exactness means corpus truthfulness.
