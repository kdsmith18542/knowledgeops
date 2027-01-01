# Trial 1: does the check find answers that really went out of date?

Written and committed before any question was written and before the documents of either version were compared.

## Data

- Documents: every Markdown file of [QuiltMesh](https://github.com/kdsmith18542/quiltmesh), a public AGPL-3.0 project by the same maintainer.
- Old version: `f4dd253e07b60129085c2f7697b62a86dbe28ada`, the last commit on `main` before 23 December 2026, US Central time.
- New version: `ee6f9d6ad992a9e087eefab95324468c6fb9659a`, the last commit before 31 December 2026.
- The two commits were chosen by date alone.
- Application: the search of [Samay](https://github.com/kdsmith18542/samay), with its default settings, five results and a separate index for each version. It is built from a separate clone, and its commit is recorded with the results.

## Questions

1. Documents are split in two by the first hex digit of the SHA-256 of their path: 0 to 3 is the development set, the rest is held out. Nothing may be tuned on the held-out set.
2. Sections of the old version with at least 80 characters are sorted by the SHA-256 of a fixed seed, their path and their first line. The first 30 of the development set and the first 90 of the held-out set are used.
3. One question is written for each section from the old version alone. It asks for one fact a reader could act on, with the exact quote that answers it. A section that states no such fact is skipped, recorded, and replaced by the next one.

**Added before any question was written or the new version was opened:** about half of the 90 held-out sections are dated test reports under `spikes/`, which rarely change, so there may be too few `outdated` answers. The next 50 held-out sections outside `spikes/` are added. The success rules apply to all 140 together, and the two groups are also reported separately.

Skipped for stating no such fact: held-out sections 54 and 94. The first 90 end at section 91.

## The right result

For each question, the answer from the old version is checked against the whole new version, before the check is run:

| Result | Meaning |
| --- | --- |
| `current` | the old answer is still right |
| `outdated` | the new documents give another answer, or the old one would now mislead |
| `gone` | the new documents no longer say it, and nothing replaces it |
| `unsure` | the new documents don't settle it |

Results are committed before the check runs. A result changed afterwards is listed in the results with its reason, and the numbers are given both ways.

## What is counted

An answer is **at risk** if its test isn't stable, or if the check reports lost or outdated evidence for it.

- **Miss:** an `outdated` answer that isn't at risk.
- **False alarm:** a `current` answer that is at risk.

`gone` and `unsure` are reported on their own. The same counts are given for:

- a plain comparison: the five results differ between the two versions in any way;
- the file changed;
- the quoted text changed, ignoring edits elsewhere in its section;
- at risk, plus stable tests that returned new text to review.

## Success

On the held-out set, all of these:

1. At least 90% of the `outdated` answers are found.
2. It misses no more of them than the plain comparison does.
3. At most 30% of the `current` answers are false alarms, and fewer than with the plain comparison.

With fewer than 20 `outdated` answers in the held-out set, the trial is inconclusive whatever the numbers say.

Every lost-evidence and outdated-evidence finding is also read by hand and reported as right or wrong.

## Made-up changes

A deliberately stale index, with the old index serving as the new one, is run as a separate demonstration. It is never counted in the numbers above.

## Known limits

- One project, one author, eight days. The result doesn't carry over to other documents.
- Claude wrote the code, the questions and the results. A person should check a sample before anyone relies on the numbers.
- Questions come from sections that existed in the old version, so the trial doesn't measure questions only new documents can answer.
- The check looks at what search returned. Nothing generates an answer.
