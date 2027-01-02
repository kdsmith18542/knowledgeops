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
   compact certificates prove a result without the pack.
3. **Recomputed audits.** Random-leaf sampling (attributed to prior work)
   plus recomputation of the returned top-k and the passages just outside it, with
   picks drawn by the verifier. See [Recomputed audits](#recomputed-audits).
4. **First integration:** QuiltMesh donor embedding spot checks, replacing the
   current 0.999 cosine tolerance with exact verification on sampled leases.

DotProof is used as the pinned exact-embedding backend; it is not rewritten
here. Samay is a separate project and not part of this design.

## Pack prototype (format 0.5)

Source: root Rust crate `knowledgeops-pack`, binary `kops-pack`.

Implemented:

- canonical pack with model binding, per-entry text/vector/leaf SHA-256 hashes, corpus,
  vector and entry Merkle roots and an index root over rounded copies of the vectors;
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
- compact exact top-k certificates with exact bounds from committed rounded copies
  (`certify`, `verify-certificate`, `src/index.rs`, `src/packed.rs`,
  `src/certificate.rs`);
- a page that runs the checks in a browser (see [Browser checker](#browser-checker));
- `convert`, which moves a pack to the current file layout and format, and `entries`, which prints
  its entries.

Not yet implemented:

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
had no `index_root`. In format 0.4 `index_root` was the root of a tree of bounding boxes; in
format 0.5 it is the root over [rounded copies](#rounded-copies). The other three Merkle roots
have not changed since 0.2.

**Upgrading.** Every older format is refused. `convert` upgrades a pack in format 0.4: it checks
the model, the entries and the three other roots, and with `--root` or a signature also the old
pack root, and then builds the index again from the stored vectors. The result is the pack that
`build` makes from the same entries. It has a new root, so the publisher has to publish that root
and sign it. A checker who trusts the old root can upgrade a copy and use the root that `convert`
prints. Packs in formats 0.1 to 0.3 must be rebuilt from their entries.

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
that a claimed ranking is the exact top-k for a trusted pack root and query, without the pack. It
gives most entries only by a small rounded copy of their vector. An exact upper bound on the
entry's cosine follows from the copy, and the entry is ruled out if that bound is below the k-th
score.

### Rounded copies

The copy of a vector `v` is a code `c` of the same length, in which every number is odd and
between -15 and 15, so it takes four bits, and two integers: `N = v·v` and `R = v·c`.

**Rule.** The code follows from the vector with integers only. Let `L` be the largest magnitude in
`v`. A number `x` is at step `s = floor(256 * |x| / L)`. Range `j` gives it the code
`2 * min(7, floor(s / j)) + 1`, with a minus sign if `x` is negative. Of the ranges 1 to 32, the one
with the largest `R / sqrt(c·c)` is used, compared exactly, and the smallest `j` of equals.

**Index.** An entry's index leaf is `hash_domain` under `knowledgeops:rounded-leaf:v1` of its entry
leaf hash (32 bytes), `N` (unsigned 128-bit little-endian), `R` (signed 128-bit little-endian) and
the packed code. `index_root` is the Merkle root over these leaves in pack order, built like the
other roots. Copies are not stored in the pack file, because they follow from the vectors.

**Packed code.** The numbers `-15, -13, ..., 15` are mapped to `0, 1, ..., 15`. Each takes four bits,
the first of each pair in the low half of its byte. With an odd length the last half is zero.

**Bound.** Let `q` be the query, `Q = q·q`, `P = c·q` and `C = c·c`. Split `v` and `q` into their
parts along `c` and orthogonal to it:

```text
v·q = R*P/C + v'·q'      with |v'|² = N - R²/C and |q'|² = Q - P²/C
```

By the Cauchy-Schwarz inequality `v'·q' <= |v'| |q'|`, so

```text
C * v·q <= U = R*P + ceil(sqrt(N*C - R²)) * ceil(sqrt(Q*C - P²))
```

The entry is ruled out only if `U / (C * sqrt(N))` is **strictly** below `D / sqrt(K)`, where `D` and
`K` are the `dot` and `entry_norm_squared` of the k-th hit. With different signs the signs decide.
Otherwise `U² * K` is compared with `D² * C² * N` as 384-bit integers, and the result is reversed
when both are negative. Square roots are integer square roots rounded up, which only raises the
bound. An entry that is ruled out is therefore neither a hit nor a tie, and its id does not matter.

Numbers that contradict each other (`R² > N*C`, or `N = 0`) are refused, and so are numbers that
would leave 128 bits. For a true copy that takes more than 2^27 dimensions.

**Why one copy of four bits.** In measurements on the packs of [real texts](../benchmarks/real-texts/README.md),
four bits gave the smallest certificates on average, among all widths from one to eight. Three copies of
2, 3 and 5 bits would take another fifth off a typical certificate. They would also need a hash for each
copy and a choice between copies for every entry, and were left out to keep the check simple.

### Certificate

One JSON object (`knowledgeops-top-k-certificate/3`) holds the pack header in `header`, the
[claimed result](#claimed-results) in `claim` and a list in `proof`. The list has one node for every
entry of the pack, in pack order. Each node is an object with one field:

| Node | Contents |
| --- | --- |
| `hit` | a returned entry: `id`, `source`, `text` and `vector` |
| `entry` | an entry that its copy does not rule out: `id`, `vector` and `corpus_leaf`, the hash of its id, source and text |
| `rounded` | an entry that its copy rules out, as a list of four strings: the entry leaf hash, `N`, `R` and the packed code |

The certificate leaves out everything that the checker can derive, such as the copies of entries
that are given with their vector.

**Packed integers.** `vector` is a base64 string (`src/packed.rs`). The
first byte is the width `w` of the largest integer in bits, and each integer follows in
`w` bits, least significant bit first. Signed integers are first mapped from
`0, -1, 1, -2, ...` to `0, 1, 2, 3, ...`. The number of integers is the model dimension in
the authenticated header. Each vector and each code has one encoding, and any other is refused. A
number in a Qwen3-Embedding-0.6B vector takes fewer than four characters.

**Verification.** The checker:

1. checks the header against the trusted root, and the claim's root, query hash, `k` and
   ranking;
2. requires exactly `entry_count` nodes, and the ids that are shown to be in ascending order;
3. computes the index leaf of every node, which for a `hit` or an `entry` includes making its copy
   from its vector, and requires their Merkle root to equal `index_root`. No part of the proof can
   then be changed, moved, left out or repeated;
4. checks every hit's id, source and exact score against its entry, and the order of the
   hits;
5. computes the exact score of every `entry`, requires it to rank after the k-th hit, and
   compares the number of equal scores with `ties_beyond_k`;
6. requires the bound of every `rounded` node to be strictly below the k-th score.

It needs no pack file. Certificates in formats 1 and 2 are refused; make them again with `certify`.

**Size.** With 1,024 numbers a `rounded` node takes about 800 bytes, and an `entry` about 3,800. On
[1,069 real texts](../benchmarks/real-texts/README.md) the median certificate at `k` = 5 takes 0.91 MB, 19%
of the 4.78 MB pack file, and the largest of 48 takes 29%. It holds 16 full vectors. Small packs save
less, because a larger part of them scores close to the k-th hit: with 50 texts the median is 43% to
53%. The README lists [more sizes](../README.md#compact-top-k-certificates).

Every entry takes at least a `rounded` node, so a certificate still grows with the pack. Packs whose
topics are far tighter than in the real texts are the exception to the gain: format 0.4 could rule out
such a topic with one box, and its certificates for the synthetic pack in the README were less than
half as large.

**Certificate or pack.** A signed pack is sent and checked once, and after that each search takes a few
milliseconds and no data. On those texts, sending the pack once takes less data than certificates from the
fifth or sixth question on. A certificate is the better choice for someone who checks
a few answers, or who may not receive the other texts.

**What it reveals.** A certificate does not contain the texts, sources or ids of entries that are ruled
out. It does contain a rounded copy of each of their vectors, and such a copy says roughly what a text
is about.

**Trust and limits.** `N`, `R` and the code of a `rounded` node are as trustworthy as the pack root and
no more. The checker sees that they are the ones the publisher committed to, and cannot see whether
they belong to the entry's vector. A publisher who commits to a false copy can hide an entry from
everyone who checks only certificates. `verify` computes every copy again from the vectors and refuses
such a pack, so one check of the whole pack by anyone settles it for that root. A certificate proves
retrieval correctness relative to the committed pack vectors, not that those vectors match the named
embedding model (use [recomputed audits](#recomputed-audits) for that) or that the text is true.

Ruling out candidates with quantized vectors and the Cauchy-Schwarz inequality is a known technique in
nearest-neighbor search. Related work on authenticated search includes V3DB, VISTA and VIDA, and
`ultrafine` has deterministic exact-search pruning. Nothing here is claimed as a new primitive.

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
