# Certificates on real texts

This benchmark measures how large and how fast [compact top-k certificates](../../docs/design.md#compact-top-k-certificates)
are on real texts, with exact vectors from DotProof.

## Result

**A typical certificate takes about a fifth of the space of the pack file.** That holds for packs of 500
texts or more. Sending the signed pack once still takes less data from the fifth or sixth question on.

Sizes at `k` = 5, with the median certificate over the queries:

| Pack | Entries | Pack file | Certificate | Share of pack file, median (range) | Full vectors held, median (range) |
| --- | --- | --- | --- | --- | --- |
| Rust errors | 50 | 0.23 MB | 0.12 MB | 53% (30% to 69%) | 26 (8 to 38) |
| | 125 | 0.56 MB | 0.21 MB | 37% (24% to 61%) | 35 (10 to 81) |
| | 250 | 1.14 MB | 0.32 MB | 28% (21% to 50%) | 39 (11 to 124) |
| | 518 | 2.35 MB | 0.53 MB | 23% (19% to 39%) | 38 (13 to 171) |
| Health | 50 | 0.22 MB | 0.10 MB | 43% (31% to 65%) | 17 (8 to 34) |
| | 125 | 0.55 MB | 0.15 MB | 28% (23% to 44%) | 17 (7 to 46) |
| | 250 | 1.10 MB | 0.24 MB | 21% (20% to 32%) | 11 (5 to 51) |
| | 551 | 2.43 MB | 0.48 MB | 20% (19% to 22%) | 12 (7 to 29) |
| Both | 100 | 0.45 MB | 0.14 MB | 32% (24% to 47%) | 20 (8 to 44) |
| | 250 | 1.12 MB | 0.28 MB | 25% (20% to 40%) | 24 (7 to 82) |
| | 500 | 2.24 MB | 0.45 MB | 20% (19% to 34%) | 16 (5 to 124) |
| | 1,069 | 4.78 MB | 0.91 MB | 19% (18% to 29%) | 16 (7 to 173) |

- **Pack file** is what `build` writes: the header, ids, sources and texts, with each vector stored
  as a certificate stores it.
- **Full vectors held** counts the returned entries and those that their rounded copy does not rule out. Every
  other entry is in the certificate by its copy.

Other values of `k`, for the full packs:

| Pack | `k` = 1 | `k` = 5 | `k` = 10 |
| --- | --- | --- | --- |
| Rust errors, 518 | 18% (18% to 30%) | 23% (19% to 39%) | 26% (21% to 50%) |
| Health, 551 | 18% (18% to 19%) | 20% (19% to 22%) | 21% (20% to 26%) |
| Both, 1,069 | 18% (18% to 24%) | 19% (18% to 29%) | 20% (19% to 34%) |

Every certificate was verified, and its result equals the full exact search. `check-certificates.py`, which
shares no code with the Rust crate, accepts all 96 certificates of the full packs at `k` = 5.

Before rounded copies, in pack format 0.4, the median certificates of the three full packs took 82%, 83%
and 81% of the pack file.

### Why

A rounded copy takes about 800 bytes in a certificate and a full vector with its hash about 3,800. In the
largest pack the copy is enough for 1,053 of 1,069 entries in the median search.

The share is larger for small packs, where more of the entries score close to the fifth result, and for
queries without a clear answer. The largest certificates hold up to 173 full vectors. The share levels off
just below a fifth, because every entry takes at least its copy.

### Certificate or pack

A certificate grows with the pack and answers one question. The signed pack is sent once, and then answers
every question without more data. In the largest pack five typical certificates take 4.5 MB and six take 5.4 MB,
against 4.78 MB for the pack.

A certificate is useful for someone who checks a few answers, or who may not receive the other texts. It still
contains a rounded copy of every vector.

### Time

Milliseconds at `k` = 5 on a GitHub `ubuntu-24.04` runner (Intel Xeon 6973P-C, one thread, Rust compiler 1.100.1),
with files already in memory. Each value is the fastest of three runs, and the median over the queries.

| | Rust errors, 518 | Health, 551 | Both, 1,069 |
| --- | --- | --- | --- |
| Check a certificate | 2.5 | 2.2 | 4.2 |
| Check the result with the pack file | 16.7 | 17.5 | 34.4 |
| Check the result with the earlier file layout | 22.5 | 24.1 | 47.3 |
| Search a pack that was checked before | 1.0 | 1.0 | 2.1 |
| Make a certificate | 16.2 | 17.1 | 33.3 |
| Build the pack | 10.9 | 11.4 | 22.5 |

GitHub's runners have different processors, so these times cannot be compared with those of other runs.
Checking a certificate takes 12% to 15% as long as checking the pack file. Checking the pack includes computing
every rounded copy again.

## Texts

| | Rust errors | Health |
| --- | --- | --- |
| Source | [rust-lang/rust](https://github.com/rust-lang/rust), `compiler/rustc_error_codes/src/error_codes` | [MedQuAD](https://github.com/abachaa/MedQuAD), `7_SeniorHealth_QA` |
| Commit | `45db38490b51c5c063087e67dcb1ad35cbd4561f` | `577bd37b96c02d1833b2c9eed2de9f96964e96cb` |
| License | MIT OR Apache-2.0, The Rust Project Contributors | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| Texts | 518 explanations of compiler errors, whole | 551 answers about 48 health topics, from NIHSeniorHealth |
| Queries | 24 messages that the compiler prints, from `tests/ui/error-codes` | 24 questions of the dataset, each on another topic |
| Chosen for | one subject | distinct topics |

MedQuAD: Asma Ben Abacha and Dina Demner-Fushman, "A Question-Entailment Approach to Question
Answering", BMC Bioinformatics 20, 511 (2019). Its answers are used with these changes: only those of
20 to 300 words, white space reduced to single spaces, and the topic's name put in front.

The texts are not in this repository; `prepare.py` writes them from the two commits. `queries.jsonl`
holds the queries exactly as the model gets them, with the search prompt published for the
model in front, and the entry that each one was written for. The queries are under the licenses
of their sources.

The smaller packs take entries in the order of a hash of their ids, so they are samples of the
full ones. At `k` = 5 the full packs return the entry that the query was written for in 22 of 24,
17 of 24 and 39 of 48 searches. This only shows that the queries fit the texts; it is not a test of
search quality.

## Files

| File | Contents |
| --- | --- |
| `prepare.py` | Writes the texts and queries |
| `queries.jsonl` | The queries and the entries they were written for |
| `sizes.json` | Every pack's root and sizes, and the smallest, median and largest certificate. It depends only on the texts and vectors |
| `timings.json` | The times above |
| `check-certificates.py` | Checks the certificates of the full packs with a second implementation |
| [`examples/certificate-benchmark.rs`](../../examples/certificate-benchmark.rs) | Builds the packs and measures them |

## Running it again

The `benchmark` workflow embeds the texts in eight parallel jobs and measures. It takes about ten
minutes, or 35 minutes of machine time. It runs when a pull request touches the benchmark, can be
started by hand from the Actions page, and is not a required check. It fails if `sizes.json`
differs or if the second implementation refuses a certificate. Its artifacts hold the texts, the vectors,
the certificates of the full packs and `searches.jsonl`, which has one line for every certificate.

**Another DotProof commit.** `DOTPROOF_COMMIT` in the workflow names the commit, and `sizes.json`
records it as `dotproof_commit`. To try another one, enter it when starting the workflow by hand.
The run says whether all vectors are equal to the recorded ones. It compares `vectors_sha256`, one
hash over the id and the 1,024 numbers of every text and query, in id order. To adopt the other
commit, change `DOTPROOF_COMMIT` and replace `sizes.json` and `timings.json` with the run's.

**On your machine.** Set up DotProof as in [Development](../../docs/development.md#recomputing-with-dotproof),
check out both sources at their commits, and run:

```sh
python3 -I benchmarks/real-texts/prepare.py --rust RUST --medquad MEDQUAD --out target/texts
dotnet run -c Release --project DOTPROOF/tools/DotProof.Embed -- --model-dir MODEL \
  --texts target/texts/embed.jsonl --out target/vectors.jsonl
cargo run --release --locked --example certificate-benchmark -- target/texts/texts.jsonl \
  target/texts/queries.jsonl target/vectors.jsonl "$(git -C DOTPROOF rev-parse HEAD)" target/results
python3 -I benchmarks/real-texts/check-certificates.py target/texts/texts.jsonl target/vectors.jsonl \
  target/results/certificates
```
