# Development

## Layout

| Path | Contents |
| --- | --- |
| `src/` | Rust crate `knowledgeops-pack` and `kops-pack` CLI: pack format, Merkle commitments, publisher signatures, index of rounded vector copies, compact top-k certificates, exact integer retrieval, audits, DotProof adapter and bounds |
| `tests/prototype.rs` | Library integration tests, including the real QuiltMesh/Qwen3 fixture |
| `tests/ranking.rs` | Exact cosine ranking compared with an independent big-integer calculation |
| `tests/recompute.rs` | Recomputed audits, with a stand-in for the model: false vectors, incomplete answers, picks and odds |
| `tests/signing.rs` | Key and signature files, refused signatures and files made by another implementation |
| `tests/pack_file.rs` | Both layouts of a pack file, upgrades with `convert`, `entries`, and altered files that must be refused |
| `tests/fixtures/` | The QuiltMesh pack in format 0.4 and the earlier file layout, and a test-only key, encrypted, with its public key and signatures for both formats. Its seeds and password are in `tests/signing.rs`. Never trust this key |
| `tests/refusals.rs` | Malformed packs, claims and command lines that must be refused |
| `tests/certificate.rs` | Compact top-k certificates, sizes, forgeries, false copies and the certificate CLI |
| `tests/cli.rs` | `kops-pack` command tests |
| `benchmarks/real-texts/` | Certificate sizes and times on real texts, and how to measure them again |
| `examples/certificate-benchmark.rs` | The program that measures them |
| `examples/` | Small synthetic entries and a real 4-snippet QuiltMesh pack with query and claimed-result fixtures |
| `web/` | The browser checker: `src/lib.rs` passes files to the checks, `page.*` and `worker.js` are the page, `build.py` builds it and `test.py` tests it |
| `docs/` | Design, prior art/roadmap and history of the former release-check work |
| `.github/workflows/ci.yml` | Format and test matrix on Linux x64/Arm64, macOS Intel and Windows, and the browser checker through `checker.yml` |
| `.github/workflows/checker.yml` | Builds the browser checker and compares it with the command line in Chrome and Firefox |
| `.github/workflows/publish-checker.yml` | Publishes the browser checker on GitHub Pages, when started by hand |
| `.github/workflows/benchmark.yml` | Measures certificates on real texts embedded with DotProof |
| `.github/workflows/recompute.yml` | Recomputes the QuiltMesh example with DotProof |
| `.github/dependabot.yml` | Weekly grouped Cargo and GitHub Actions updates |

## Build and test

Requires Rust 1.88+ (developed with Rust 1.100).

`Cargo.toml` declares this version, and `cargo update` then selects dependency versions that
support it.

```sh
cargo fmt --all --check
cargo test --locked --workspace
```

## Browser checker

```sh
python3 web/build.py
cargo build
python3 web/test.py --driver chromedriver
```

`web/build.py` writes `target/checker.html` and prints its SHA-256. The compiler version is fixed
in `web/rust-toolchain.toml`, because it decides the bytes of the WebAssembly module; update it by
hand. Two builds of one commit on the same operating system and processor type give the same
file, and CI checks this. Other systems can give a file with other bytes. The built page is not
committed.

`web/test.py` gives good, damaged and forged files to the page in a real browser and to
`kops-pack`. Both must accept the same files and refuse the others for the same reasons. It
needs a browser with its WebDriver: `chromedriver`, `geckodriver` or `WebKitWebDriver`. `--browser`
names the browser's program if the driver does not find it.

On a web server, also send `frame-ancestors 'none'` in a `Content-Security-Policy` header if the
server allows it. A page cannot set that itself. Without the header another site can show the page
inside its own, so the page's script hides the form there and asks for a tab of its own.

### Publishing it

The `publish-checker` workflow puts the page on GitHub Pages, at
<https://kdsmith18542.github.io/knowledgeops/>. Merging a change does not publish
it: the workflow runs only when someone with write access starts it, and it fails while Pages is
off.

Once, as an administrator of the repository:

1. In **Settings > Pages**, set **Source** to **GitHub Actions**. Do not choose a branch, which
   would publish the repository's files instead.
2. In **Settings > Environments > github-pages**, check that `main` is the only branch that may
   deploy. Add yourself as a required reviewer if every publication should wait for an approval.

To publish or update the page, open **Actions > publish-checker**, choose **Run workflow** and
keep `main` selected.

- The workflow builds the page from that commit and runs the browser tests. Only the file that
  passed them, from the same run, is deployed.
- It does nothing on another branch. The environment rule in step 2 also holds against a branch
  that changes the workflow. Pull requests and forks cannot start it.
- Only the `publish` job can write to Pages, and it runs no code from this repository.
- The last job downloads the published page and compares its SHA-256. If that job fails, the page
  is already public and needs a look.
- Running an old run again publishes that run's commit.

To take the page down, choose **Unpublish site** in **Settings > Pages**.

GitHub Pages cannot send a `frame-ancestors` header. All Pages sites of one account share one
origin, so a page in another repository of the same account could open this one and change what it
shows. Publish nothing there that you do not trust.

### Checking a published copy

The workflow's summary shows the SHA-256 of the page. GitHub also keeps a signed attestation that
names the commit and workflow that made it:

```sh
curl -fsSo checker.html https://kdsmith18542.github.io/knowledgeops/
gh attestation verify checker.html --repo kdsmith18542/knowledgeops \
  --signer-workflow kdsmith18542/knowledgeops/.github/workflows/publish-checker.yml \
  --source-ref refs/heads/main
```

Use `curl`, because a browser's **Save page as** can change the file. To depend less on GitHub,
build the same commit with `python3 web/build.py` on x64 Linux and compare the hashes. Both show
what the server sent to `curl`. To be sure of the page you use, open the file you checked.

## Real fixture

`examples/quiltmesh-pack.json` was built with DotProof exact Qwen3-Embedding-0.6B
vectors; model/config/tokenizer SHA-256 values match DotProof's pinned hashes.
It is a small 4-snippet fixture, not a claim about retrieval quality on a full
corpus. The source snippets are in `examples/quiltmesh-snippets.jsonl`. The query is in
`examples/quiltmesh-query.json` as a vector only. Its text was not recorded, so that vector
cannot be recomputed. `tests/fixtures/quiltmesh-pack-indented.json` is the same pack in format 0.4 and
the earlier file layout. `convert` must turn it into the example pack, byte for byte.

Its pack root is
`e832253460673c880d4105faf96a86a4bd1d4f0eb99480a9584fa47ac17760da`.
When the fixture or the pack format changes, update this value, the README, `QUILTMESH_ROOT`
in the test files and `ROOT` in `.github/workflows/recompute.yml`, write
`examples/quiltmesh-claimed.json` again with `query`, and sign the new root with the
test-only key in `tests/fixtures/`.

`import-dotproof` joins DotProof vector JSONL with text JSONL:

```sh
cargo run --quiet -- import-dotproof \
  --vectors dotproof.jsonl --texts texts.jsonl --out entries.jsonl
cargo run --quiet -- build --entries entries.jsonl --out pack.json \
  --model-name Qwen3-Embedding-0.6B \
  --weights-sha256 0437e45c94563b09e13cb7a64478fc406947a93cb34a7e05870fc8dcd48e23fd \
  --config-sha256 b5bf1f51fc45be473a54718cef92448d90a1be001bf9b9a44b8c7f10a19feaa9 \
  --tokenizer-sha256 def76fb086971c7867b829c23a26261e38d9d74e02139253b38aeb9df8b4b50a \
  --arithmetic dotproof-int/3 --activation-bits 16 --dimension 1024 --chunking manual-snippets-v1
```

`.github/workflows/recompute.yml` recomputes the four vectors with DotProof on GitHub's
runners, and all of them are equal bit for bit. The tests run without the model:
`tests/recompute.rs` compares the stored vectors with the SHA-256 values that DotProof
printed in that workflow, then uses them as DotProof's answers.

## Recomputing with DotProof

**On GitHub.** The `recompute` workflow audits the QuiltMesh pack and its example search
through `audit-start`, `DotProof.Embed` and `audit-finish`, and checks that a copy of the
pack with one swapped vector is refused. It runs when a pull request touches the workflow,
`src/recompute.rs`, `src/dotproof.rs`, `src/pack_file.rs` or the QuiltMesh example files, and can be started by
hand from the Actions page. It is not a required check. It pins a DotProof commit and the
model's revision, and caches the model files.

**On your machine.** An audit needs .NET and the model:

1. Clone [DotProof](https://github.com/kdsmith18542/dotproof) and install the .NET 11 SDK.
2. Download `config.json`, `tokenizer.json` and `model.safetensors` of
   [Qwen3-Embedding-0.6B](https://huggingface.co/Qwen/Qwen3-Embedding-0.6B) at revision
   `97b0c614be4d77ee51c0cef4e5f07c00f9eb65b3` into one folder outside this repository.
   `DotProof.Embed` checks all three by SHA-256.
3. Follow [Recomputed audits](../README.md#recomputed-audits) in the README. For the
   fixture, `--samples 4` recomputes every entry.

DotProof reports 24 to 29 seconds for 20 passages of 250 tokens on four CPU threads, without
the time to load the model; older CPUs are slower. In the workflow, loading the model takes
about 7 seconds and the four short QuiltMesh texts take 1.3 seconds.

The hashes and settings in `src/recompute.rs` are those of `DotProof.Embed`. If DotProof
changes its model or arithmetic, update them there.

## Signatures

The files in `tests/fixtures/` were made with OpenSSL's Ed25519, ML-DSA-65, Argon2id and
AES-256-GCM, so the tests check the signed bytes, the key id and the encrypted key format
against a second implementation. The `ml-dsa` crate runs
the NIST ACVP and Wycheproof vectors in its own test suite.

Create real signing keys outside the repository. `signing-key.json` is ignored by Git as a
precaution.

## Repository workflow

`main` is protected: changes go through a pull request, required `Checks` must be
green, and GitHub Actions are pinned to full commit SHAs. Private working notes
belong in `internal-docs/`, which is ignored and must never be tracked.
