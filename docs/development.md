# Development

The first version is being built in Phase 1. The specification pack is under [`docs/`](README.md) and is tracked by
[`docs/MANIFEST.sha256`](MANIFEST.sha256) and
[`docs/knowledgeops-spec-pack-0.2.0.zip`](knowledgeops-spec-pack-0.2.0.zip).
See
[`docs/10-implementation-roadmap.md`](10-implementation-roadmap.md) for the
phases and exit gates.

## Layout

| Path | Contents |
| --- | --- |
| `src/KnowledgeOps.Core/` | Reading documents, sections, alignment, test labels, findings and gates. It has no package dependencies |
| `src/KnowledgeOps.Targets/` | Asking an application: local command, HTTP, saved responses and the built-in keyword search |
| `src/KnowledgeOps.Cli/` | The `knowledgeops` command |
| `tests/KnowledgeOps.UnitTests/` | Unit tests |
| `tests/KnowledgeOps.FakeApp/` | A small program that the tests check as if it were an application |
| `trials/` | Trials on real document updates: protocol, questions, scripts and results |
| `docs/` | Specification pack: charter, requirements, architecture, domain model, engine specs, security, roadmap, backlog and agent rules |
| `docs/docs/adr/` | Architecture decision records included in the spec pack |
| `docs/schemas/` | Illustrative JSON example contracts (not frozen production schemas) |
| `docs/knowledgeops-spec-pack-0.2.0.zip` | Packaged copy of the 0.2.0 specification pack |
| `scripts/build-spec-pack.py` | Rebuilds the hash list and zip after a specification edit |
| `scripts/ci-check.py` | Dependency-free repository and specification validation |
| `.github/workflows/ci.yml` | Documentation and repository checks |
| `.github/dependabot.yml` | Weekly grouped GitHub Actions updates |

The full planned layout is in
[`docs/02-system-architecture.md`](02-system-architecture.md), section 6.

## Building and testing

You need the [.NET 11 SDK](https://dotnet.microsoft.com/download):

```sh
dotnet build
dotnet test
```

The projects in `src` are built for .NET 10 and .NET 11. With only the .NET 10
SDK, set the environment variable `KnowledgeOpsTfm` to `net10.0` first.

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

There is no package or release workflow yet.

## Continuous integration

`.github/workflows/ci.yml` runs on pushes to `main`, pull requests and manual
dispatches. It runs the repository checks on Linux, macOS and Windows, and builds
and tests the code on Linux x64 and Arm64, macOS and Windows with .NET 11, and on
Linux with only .NET 10. The final `Checks` job passes only if all of them did,
and `main` requires it. All Actions are pinned to full commit SHAs; Dependabot
updates them weekly.

## Status and decisions

- Specification pack version: `0.2.0` (2026-12-31).
- Implementation status: Phase 1 started; see
  [`docs/10-implementation-roadmap.md`](10-implementation-roadmap.md).
- License: Apache 2.0, chosen on 31 December 2026.
- Product name: an open Phase 0 decision; “KnowledgeOps” is the working
  descriptor and repository name.
- Security requirements and non-goals: [`docs/09-security-and-privacy.md`](09-security-and-privacy.md)
  and [`../SECURITY.md`](../SECURITY.md).
