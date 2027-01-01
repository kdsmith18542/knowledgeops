# KnowledgeOps

[![CI](https://github.com/kdsmith18542/knowledgeops/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/kdsmith18542/knowledgeops/actions/workflows/ci.yml)
[![Status: specification pack 0.2.0](https://img.shields.io/badge/status-specification%20pack%200.2.0-yellow)](docs/README.md)

A release check for the documents behind a RAG system. When documents change,
KnowledgeOps is designed to show which answers the change put at risk, before
the update goes live.

The planned first version is one command that:

1. compares the old and new documents section by section;
2. re-checks every test label against the new text;
3. runs the same tests on both versions of the RAG application you already run;
4. reports lost evidence, outdated evidence and permission leaks;
5. writes a release record and returns pass, fail or incomplete for CI.

It will not need a server, database, GPU or model provider.

Other tools already do parts of this. The closest ones, and how KnowledgeOps is
meant to differ, are in [docs/14-related-work.md](docs/14-related-work.md).

## Status

- Current revision: **specification pack 0.2.0** (2026-12-31).
- **The first version is being built.** So far the command reads two document
  folders and compares their sections, and the library re-checks test labels. It
  can't test an application yet. See the
  [MVP backlog](docs/11-mvp-backlog.md).
- The product name and license are open decisions.
- Planned stack: .NET 10/C#, plain files for the first version, and PostgreSQL
  once releases can be switched and rolled back.

## Try it

You need the [.NET 11 SDK](https://dotnet.microsoft.com/download).

```sh
git clone https://github.com/kdsmith18542/knowledgeops
cd knowledgeops
dotnet run --project src/KnowledgeOps.Cli -f net11.0 -- compare --old OLD_DOCS --new NEW_DOCS
```

Each section is listed as unchanged, moved, edited, added, removed or unclear.
Markdown and plain text are read; other files are listed with a reason.

## Documentation

The [specification pack index](docs/README.md) lists every document. Good
starting points:

| Document | Purpose |
| --- | --- |
| [Project charter](docs/00-project-charter.md) | What it is for, and what it is not |
| [MVP backlog](docs/11-mvp-backlog.md) | What gets built first |
| [Evaluation](docs/07-mutation-and-evaluation.md) | How tests and findings work |
| [Research plan](docs/12-research-and-benchmark-plan.md) | How it will be measured, and when to stop |
| [Development](docs/development.md) | Repository layout and checks |
| [Changelog](CHANGELOG.md) | What changed between specification versions |

## Security

Report vulnerabilities privately as described in [SECURITY.md](SECURITY.md).
Do not commit private documents, prompts, credentials or project data to this
repository.
