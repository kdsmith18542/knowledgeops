# Certificates on real texts

This benchmark measures how large and how fast [compact top-k certificates](../../docs/design.md#compact-top-k-certificates)
are on real texts, with exact vectors from DotProof.

## Result

**On these texts a certificate saves little.** At `k` = 5 a typical one takes 81% to 87% of the
space of the whole pack stored with the same packed vectors. It is smaller because it leaves
out most texts. It holds nearly as many vectors as the pack.

Sizes at `k` = 5, with the median certificate over the queries:

| Pack | Entries | Pack file | Packed form | Certificate | Share of packed form, median (range) | Entries pruned | Vectors held |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Rust errors | 50 | 0.89 MB | 0.23 MB | 0.19 MB | 84% (83% to 86%) | 0 | 50 |
| | 125 | 2.22 MB | 0.56 MB | 0.47 MB | 83% (83% to 85%) | 6 | 125 |
| | 250 | 4.44 MB | 1.14 MB | 0.93 MB | 82% (82% to 83%) | 10 | 250 |
| | 518 | 9.20 MB | 2.35 MB | 1.93 MB | 82% (81% to 82%) | 40 | 518 |
| Health | 50 | 0.88 MB | 0.22 MB | 0.19 MB | 87% (86% to 88%) | 0 | 50 |
| | 125 | 2.20 MB | 0.55 MB | 0.47 MB | 85% (85% to 86%) | 4 | 125 |
| | 250 | 4.40 MB | 1.10 MB | 0.93 MB | 84% (83% to 85%) | 76 | 250 |
| | 551 | 9.70 MB | 2.43 MB | 2.03 MB | 83% (79% to 84%) | 310 | 549 |
| Both | 100 | 1.77 MB | 0.45 MB | 0.38 MB | 84% (83% to 86%) | 2 | 100 |
| | 250 | 4.42 MB | 1.12 MB | 0.93 MB | 84% (81% to 85%) | 52 | 250 |
| | 500 | 8.84 MB | 2.24 MB | 1.85 MB | 82% (76% to 83%) | 232 | 500 |
| | 1,069 | 18.90 MB | 4.78 MB | 3.90 MB | 81% (67% to 83%) | 636 | 1,057 |

- **Pack file** is what `build` writes: indented JSON with one number per line.
- **Packed form** is the same header, ids, sources and texts with each vector stored as a
  certificate stores it, and without the hashes that a checker recomputes. It is the fair
  comparison, and a checker can confirm the pack root from it.
- **Vectors held** counts one for a returned or single entry and two for a pruned subtree, whose
  box takes two vectors.

Other values of `k`, for the full packs:

| Pack | `k` = 1 | `k` = 5 | `k` = 10 |
| --- | --- | --- | --- |
| Rust errors, 518 | 80% (78% to 82%) | 82% (81% to 82%) | 82% (82% to 83%) |
| Health, 551 | 80% (75% to 83%) | 83% (79% to 84%) | 84% (83% to 85%) |
| Both, 1,069 | 77% (60% to 83%) | 81% (67% to 83%) | 82% (78% to 83%) |

Every certificate was verified, and its result equals the full exact search.

### Why

Most pruned subtrees are pairs of entries. A pair's box takes as much space as its two
vectors, so pruning it saves nothing. Larger boxes are loose in 1,024 dimensions: each
coordinate takes its extreme from a different entry, and the sum over all coordinates is far
above the score of any real entry. Having 48 health topics, or two unrelated subjects, lets more
entries be pruned but seldom in large groups.

A certificate grows in proportion to the pack. Growing from 50 to 551 entries moves the share by
only 2 to 4 percentage points.

### Time

Milliseconds at `k` = 5 on a GitHub `ubuntu-24.04` runner (AMD EPYC 9V74, one thread, Rust compiler 1.100.1),
with files already in memory. Each value is the fastest of three runs, and the median over the queries.

| | Rust errors, 518 | Health, 551 | Both, 1,069 |
| --- | --- | --- | --- |
| Check a certificate | 13.7 | 11.7 | 21.7 |
| Check the result with the packed form | 22.5 | 23.8 | 47.1 |
| Check the result with the pack file | 34.2 | 36.3 | 71.3 |
| Search a pack that was checked before | 1.3 | 1.4 | 2.6 |
| Make a certificate | 35.7 | 38.5 | 75.7 |
| Build the pack | 18.2 | 19.5 | 39.0 |

Checking a certificate takes 46% to 61% as long as checking the packed form. A checker with several
questions about one pack does better with the pack: it is checked once, and each exact search then
takes under 3 milliseconds.

### What would make certificates smaller

Tighter bounds for single entries, more than for groups. In each of these packs the fifth result
scores well above most entries, so a rounded copy of a vector, with a bound on its rounding error,
would be enough to rule out most of them. That needs the rounded copies to be committed in the pack,
which is a new pack format. It is not implemented.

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
| [`examples/certificate-benchmark.rs`](../../examples/certificate-benchmark.rs) | Builds the packs and measures them |

## Running it again

The `benchmark` workflow embeds the texts in eight parallel jobs and measures. It takes about ten
minutes, or 35 minutes of machine time. It runs when a pull request touches the benchmark, can be
started by hand from the Actions page, and is not a required check. It fails if `sizes.json`
differs. Its artifacts hold the texts, the vectors and `searches.jsonl`, which has one line for
every certificate.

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
```
