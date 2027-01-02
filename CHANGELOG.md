# Changelog

## [Unreleased]

### Added

- Certificates hold a 4-bit rounded copy of the vector in place of most full vectors, with an exact
  bound that rules the entry out. On 1,069 real texts a typical certificate
  at `k` = 5 takes 0.91 MB instead of 3.90 MB, which is 19% of the pack file instead of 81%.
  `benchmarks/real-texts/check-certificates.py` checks the benchmark's certificates with a second
  implementation.
- `convert` upgrades a pack in format 0.4 to format 0.5 from its stored vectors. Library function
  `upgrade_pack`.
- A browser checker in `web/`: one HTML file that runs `verify`, `verify-certificate` and
  `verify-retrieval` as WebAssembly, without an installation or any connection.
  `web/build.py` builds it, and CI compares it with the command line in Chrome and Firefox.
- The browser checker is online at <https://kdsmith18542.github.io/knowledgeops/>.
- A `publish-checker` workflow that puts the browser checker on GitHub Pages when started by hand.
  It publishes only a page from `main` that passed the browser tests in the same run, and records
  a signed attestation of its source.
- The browser checker hides its form when another page shows it inside itself.
- `Query::from_json` in the library reads a query file.
- Pack files take about a quarter of the space. `build` writes the packed layout
  `knowledgeops-pack-file/1`, which stores each vector as a packed string and leaves out the
  hashes that follow from an entry's content. On 1,069 real texts the file takes 4.78 MB
  instead of 18.90 MB, and checking a result with it takes about a fifth less time. Pack roots and signatures do not change. Files in the earlier indented
  layout are still read.
- `convert` writes an existing pack in the packed layout, and `entries` prints a pack's
  entries as JSON lines that `build` accepts.
- Library module `pack_file`, with `Pack::from_json` and `Pack::to_json`, and
  `Pack::raw_entries`.
- A benchmark of certificates on 1,069 real texts with DotProof vectors
  ([results](benchmarks/real-texts/README.md)) and a `benchmark` workflow that repeats it.
- Compact exact top-k certificates: `certify` writes a certificate and `verify-certificate` checks it
  with only the certificate, query, `k` and a trusted root or signature, without the pack. Library
  modules `index`, `packed` and `certificate`.
- Publisher signatures over the pack root, using Ed25519 and ML-DSA-65 together.
  `keygen` creates a key and `sign` writes a detached signature file.
- Private keys encrypted under a password with Argon2id and AES-256-GCM, chosen with
  `--password-env`. `keygen --unencrypted` writes a key without encryption.
- Every command that requires `--root` accepts `--signature` with `--trust` instead, or
  as well. The pack format and existing pack roots do not change.
- `audit-start` and `audit-finish`: audits that pick entries with fresh randomness and
  compare vectors recomputed by DotProof with the pack exactly. They cover a whole pack or
  one search result, including the query's vector when its text is given.
- Library module `recompute`.
- A `recompute` workflow that audits the QuiltMesh example with DotProof. Its four vectors
  are equal bit for bit.
- Query files can have a `text` beside `vector`.
- Library module `signing`, whose `PackSignature::verify` returns a `TrustedRoot`.

### Security

- Packs are verified against a pack root that the checker supplies. Previously a
  pack was compared only with the hashes stored inside it, so a pack that was
  changed and rebuilt passed every check.
- The pack root also covers the chunking label and the entry count, which no hash
  covered before.

### Fixed

- A pack in the indented layout with vectors of different lengths is refused with the reason.
  Previously verification stopped with a crash.

### Changed

- **Breaking:** the pack format is now `knowledgeops-exact-pack/0.5`. Its index root commits to rounded
  copies of the vectors in place of bounding boxes, so every pack root changes. Upgrade a pack in
  format 0.4 with `convert`, then publish the new root and sign the pack again; signing keys do not
  change. Roots and signatures for the old pack do not cover the new one.
- **Breaking:** the certificate format is now `knowledgeops-top-k-certificate/3`. Certificates in
  formats 1 and 2 are refused; make them again with `certify`. In the library, `ProofNode` has the
  variants `Hit`, `Entry` and `Rounded`, and `proof` is a list.
- **Breaking:** for topics that are far tighter than in the real texts, certificates are larger than
  before: 1.88 MB instead of 0.78 MB for a synthetic pack of 2,000 entries in 20 topics.
- **Breaking:** builds from before the packed layout cannot read the files that `build` and
  `convert` write; update them first. Programs that read a pack's JSON directly find the
  header under `header` and vectors as strings. Use `entries` or `Pack::from_json` instead
  of reading the JSON.
- **Breaking:** a pack file with an unknown field is refused, in either layout, and so is an
  unknown field in a certificate's header. Previously they were ignored.
- **Breaking:** `save_pack` refuses a pack with an entry that does not match its own hashes or
  the model's dimension.
- **Breaking:** `query` writes a claim in the format `knowledgeops-retrieval-claim/1`, which
  names the pack root, the query vector's hash and `k` besides the ranking and hits.
  `verify-retrieval`, `audit-retrieval` and `audit-finish` accept only this format and check
  every field, including each hit's source and `ties_beyond_k`. Previously a false source
  and a missing score were accepted. Write older claims again with `query`.
- **Breaking:** verification refuses packs that `build` would not write: packs without
  entries, with an empty id or with entries out of id order. `build` refuses an empty pack
  too. Packs made by `build` from at least one entry are not affected by this.
- **Breaking:** the weights, config and tokenizer hashes must be SHA-256 hashes or
  `unspecified`. `build` and verification refuse any other text. Rebuild a pack that has
  other text there; its pack root changes.
- **Breaking:** every command refuses an option that is unknown, repeated or without a value.
  Previously most commands ignored them.
- **Breaking:** in the library, `Claim` replaces `parse_claimed`, `output_hits` and
  `QueryOutput`. `verify_claimed_retrieval`, `audit_retrieval` and `recompute::finish` take a
  `Claim`, and the fields of `ClaimedHit` are all required.
- **Breaking:** packs in formats 0.1, 0.2 and 0.3 are refused. Rebuild them with `build` from the
  original entries and the same options, or recover the entries from a pack you trust in one of these
  formats: `jq -c '.entries[] | {id, source, text, vector}' old-pack.json > entries.jsonl`.
- **Breaking:** `verify`, `query`, `verify-retrieval`, `audit`, `audit-retrieval`,
  `margin` and `audit-plan` require `--root`. `build` prints the pack root, and the
  new `root` command prints it for an existing pack.
- **Breaking:** `verify_pack`, `verify_claimed_retrieval`, `audit_leaf_sample` and
  `audit_retrieval` take a `TrustedRoot`. `verify_leaf_proof` takes the pack
  header, a `TrustedRoot`, the entry and its proof. `check_consistency` keeps the
  previous self-check.
- **Breaking:** results are ranked by exact cosine similarity instead of the raw dot
  product, which favored longer vectors. Packs name the rule in `ranking`, and the
  pack root covers it. Queries can return a different order, so regenerate claimed
  results with `query`.
- **Breaking:** a score is an object with `dot`, `entry_norm_squared` and
  `query_norm_squared` instead of one number. Claimed results with the previous
  scores are refused.
- **Breaking:** `margin` reports `margin_at_least`, a lower bound on the cosine gap,
  instead of `margin`. `audit-plan` reports it instead of `query_margin`.
- **Breaking:** all-zero vectors are refused in packs and as queries.
- `query`, `margin`, `audit-plan` and `audit-retrieval` output includes `ranking`. A
  claimed result that names a different ranking is refused.
- Audit reports include `trusted_root`.
- **Breaking:** `audit-plan` reports `random_population` and
  `chance_samples_include_one_bad_entry` instead of `leaf_detection_if_all_sampled`, which
  counted returned and boundary entries and overstated the chance of finding any other
  entry. The picks for a given seed do not change.
- `audit` and `audit-retrieval` reports include `vectors_recomputed`, which is always
  `false`. `audit-plan` is no longer described as margin-aware, because the margin never
  affected its picks.
- Pivoted to **Exact Retrieval Certificates** for portable retrieval packs; the
  former RAG release-check specs, .NET check command and trials were removed
  from the moving tree and preserved in Git history (see [docs/history.md](docs/history.md)).
- Replaced the repository scaffold with a root Rust crate `knowledgeops-pack`
  and CLI `kops-pack`: canonical pack with model binding, corpus/vector/entry
  Merkle roots and proofs, exact integer top-k, `verify`, `verify-retrieval`
  and deterministic leaf-sampling audits.
- Added `import-dotproof` for DotProof JSONL vectors (base64 little-endian
  int32 Q16.16) and `audit-retrieval` (returned-passage proofs, exact ranking
  and leaf samples).
- Added a real 4-snippet QuiltMesh pack built with DotProof exact
  Qwen3-Embedding-0.6B vectors (`examples/quiltmesh-pack.json`), plus query and
  claimed-result fixtures.
- Added `bounds` library/CLI for random-leaf detection probability and required
  sample sizes.
- Added `margin` and `audit-plan` CLI/library for exact boundary margin and
  returned/boundary/sampled audit target selection.
- `Cargo.toml` declares Rust 1.88 as the minimum, and dependency updates respect it.
- CI now checks Rust formatting and tests; Dependabot tracks Cargo and GitHub
  Actions.

## Former release-check versions

The 0.1.0 and 0.2.0 specification work is historical; see
[docs/history.md](docs/history.md) and commit `88c1942`.
