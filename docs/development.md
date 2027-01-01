# Development

KnowledgeOps is currently a specification-only repository. The complete spec
pack is under [`docs/`](README.md) and is tracked by
[`docs/MANIFEST.sha256`](MANIFEST.sha256) and
[`docs/knowledgeops-spec-pack-0.2.0.zip`](knowledgeops-spec-pack-0.2.0.zip).
Implementation has not started; see
[`docs/10-implementation-roadmap.md`](10-implementation-roadmap.md) for the
phases and exit gates.

## Layout

| Path | Contents |
| --- | --- |
| `docs/` | Specification pack: charter, requirements, architecture, domain model, engine specs, security, roadmap, backlog and agent rules |
| `docs/docs/adr/` | Architecture decision records included in the spec pack |
| `docs/schemas/` | Illustrative JSON example contracts (not frozen production schemas) |
| `docs/knowledgeops-spec-pack-0.2.0.zip` | Packaged copy of the 0.2.0 specification pack |
| `scripts/build-spec-pack.py` | Rebuilds the hash list and zip after a specification edit |
| `scripts/ci-check.py` | Dependency-free repository and specification validation |
| `.github/workflows/ci.yml` | Documentation and repository checks |
| `.github/dependabot.yml` | Weekly grouped GitHub Actions updates |

The planned implementation layout is described in
[`docs/02-system-architecture.md`](02-system-architecture.md): one .NET 10/C#
command (`src/KnowledgeOps.*`), versioned schemas (`schemas/v1`), and unit,
contract, golden and real-revision tests. No application projects exist yet.

## Editing the specifications

After changing a numbered document, a decision record, an example schema,
`docs/README.md` or `docs/CHANGELOG.md`, rebuild the hash list and zip:

```sh
python3 scripts/build-spec-pack.py
```

For a new specification version, change `VERSION` in that script first. The
script packs a fixed set of public files. Private notes belong in
`internal-docs/`, which Git ignores.

## Repository checks

Run from the repository root with Python 3.10+:

```sh
python3 scripts/ci-check.py
```

The check verifies:

- required repository and specification files exist;
- every entry in `docs/MANIFEST.sha256` matches the file under `docs/`;
- the current zip contains the same manifest and files with matching content;
- illustrative JSON files under `docs/schemas/` parse as JSON;
- relative Markdown links in the repository and specification files resolve;
- the hash list covers every specification file, and nothing from
  `internal-docs/` is tracked or packed;
- every GitHub Actions `uses:` reference in `.github/workflows/` is pinned to a
  full 40-character commit SHA (except local `./` actions);
- Dependabot tracks GitHub Actions.

There is no build, test suite or package to build yet. When Phase 1 adds the
.NET solution, CI will add the cross-platform build/test matrix, conformance
gates, packaging and a manual release workflow. No release workflow or
artifacts exist while the repository is specification-only.

## Continuous integration

`.github/workflows/ci.yml` runs the repository checks on pushes to `main`, pull
requests and manual dispatches on Linux x64, macOS Intel (`macos-26-intel`) and
Windows. A final `Checks` job aggregates the matrix. All Actions are pinned to
full commit SHAs; Dependabot updates them weekly.

`.github/workflows/` intentionally contains no release, nightly or product-build
workflow yet because there is no implementation or release artifact to
validate.

## Status and decisions

- Specification pack version: `0.2.0` (2026-12-31).
- Implementation status: not started; see
  [`docs/10-implementation-roadmap.md`](10-implementation-roadmap.md).
- Product name and license: open Phase 0 decisions; “KnowledgeOps” is the
  working descriptor and repository name.
- Security requirements and non-goals: [`docs/09-security-and-privacy.md`](09-security-and-privacy.md)
  and [`../SECURITY.md`](../SECURITY.md).
