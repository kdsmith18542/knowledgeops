# Security policy

## Supported versions

KnowledgeOps is an early prototype. Security fixes go into the `main` branch.
There are no published releases yet.

## Reporting a vulnerability

Please do not report a vulnerability in a public issue, pull request or
discussion. [Report it privately on GitHub](https://github.com/kdsmith18542/knowledgeops/security/advisories/new)
instead. Include the affected revision, reproduction details and the potential
impact.

Do not include real credentials, private source code, customer data or active
attack payloads. Use minimal examples and describe the impact instead.

## Current scope

The repository contains an early Rust prototype for Exact Retrieval
Certificates; design notes are in [docs/design.md](docs/design.md). Useful
reports at this stage include:

- cryptographic or protocol weaknesses in pack manifests, Merkle proofs,
  commitments, pack signatures, key files, authenticated pruning bounds, compact top-k
  certificates, exact integer retrieval, sampling audits or claimed-retrieval verification
- tampering, scale or denial-of-service issues in the prototype CLI
- answers of the browser checker in `web/` that differ from the command line or claim more than
  was checked, and ways for a file to run code in the page or connect from it
- broken repository checks or CI workflows that could be bypassed
- misleading claims about implemented or verified behavior

## Known limits

- This is an early prototype; no security guarantee or production readiness is
  claimed.
- A recomputed audit trusts whoever ran DotProof. Answers copied from the pack would pass,
  so never accept them from the pack's maker.
- A recomputed audit shows nothing about entries it did not pick. The reported chance
  assumes a random seed drawn after the pack was fixed. It does not hold for a seed
  given with `--seed` that the maker could know, or when audits are repeated and only one is
  shown.
- `audit` and `audit-retrieval` recheck what `verify` and `verify-retrieval` check. They do
  not recompute vectors, and their `--seed` defaults to a fixed value.
- DotProof ignores text past 2,048 tokens, so a recomputed vector says nothing about it.
- Checks are only as trustworthy as the pack root or public key given to them. The
  checker must get it from the publisher over a trusted channel, not from the pack,
  the signature or a copy of them.
- A valid signature shows that the holder of the private key signed the pack. Neither a
  signature nor a matching pack root shows that the vectors are the named model's
  output for its text; only a recomputed audit does, for the entries it picks.
- A compact top-k certificate rules most entries out by the rounded copies of their vectors that
  the pack root commits to. Its checker cannot see whether those copies are true. A publisher who
  commits to a false copy can hide an entry from certificate checkers, and `verify` on the whole
  pack finds it. Rely on certificates only for a pack that you or someone you trust has
  verified.
- A certificate shows the id and full vector of some entries that were not returned, and a rounded
  copy of the vector of every other one. Their texts and sources are not in it, but a vector says
  roughly what its text is about. Do not treat a certificate as hiding the rest of the pack.
- A compact certificate shows retrieval correctness relative to the committed pack, not embedding
  fidelity or truthfulness. `audit-start`/`audit-finish` recompute embeddings only for picked
  entries.
- The browser checker is as trustworthy as the place it came from. Whoever serves or changes the
  file can make it accept anything, and browser extensions can read and change any page. Before
  relying on a copy from a web address, [compare it with the source](docs/development.md#checking-a-published-copy).
- Files chosen in the browser checker stay on the device, but a web server that supplies the page
  sees that it was requested and from which network address.
- Signatures carry no date, and a publisher's older pack keeps a valid signature. A
  checker who needs the current version must learn its root from the publisher.
- Encryption protects a private key file only while it is stored. Anyone who gets the
  file can guess passwords offline, so a weak password gives little protection.
  Software running as the same user can read the password from the environment or the
  key from memory while it is in use. Keys and passwords are wiped from the program's
  memory after use where possible, but copies can remain, for example in the
  environment or in swapped memory.
- A file made with `keygen --unencrypted` has no such protection: anyone who can read it
  can sign as the publisher. On Windows, private key files get the folder's default
  permissions.
- There is no key rotation or revocation. If a private key is exposed, every checker has
  to be told to stop trusting its public key.
- ML-DSA-65 comes from the RustCrypto `ml-dsa` crate and Argon2id from its `argon2`
  crate. Neither is known to have been independently audited. A signature also needs a valid Ed25519 half, so a flaw in one
  algorithm or library alone is not enough to forge one.
- Larger Qwen3 retrieval packs, QuiltMesh integration and performance claims are planned,
  not completed.
- Model outputs and retrieved passages are not proof of truthfulness.
- The project is not a DLP system or secure enclave.
