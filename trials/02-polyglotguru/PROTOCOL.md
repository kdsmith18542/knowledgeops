# Trial 2: is the check better than one simple rule?

Written and committed before any section was read, any question was written or
the two versions were compared, apart from counting which files differ.

In the [first trial](../01-quiltmesh/RESULTS.md), asking only "did the quoted
text change?" found 12 of 13 outdated answers with no false alarms. The check
found 13, with many more false alarms. This trial asks whether the rest of the
tool earns its place.

## Data

- Documents: every Markdown file of [Polyglot.Guru](https://github.com/kdsmith18542/polyglotguru), a public Apache-2.0 project by the same maintainer.
- Old version: `236e3fd766677327fa20e4d284146a2b837d5cd6`, the last commit before 19 December 2026, US Central time. It comes before the busiest days of changes.
- New version: `de178fafb8381444029cb02c20f3a04b70959b33`, the last commit before 1 January 2027.
- The commits were chosen by date and by the number of changes, not by content.
- Application: [Samay](https://github.com/kdsmith18542/samay) at `758ef5acefac8c3457523bd0dd7bf2f681b3b4dd`, set up as in the first trial: default settings, no model, five results, a separate index for each version.

## Questions

65 old files have 340 sections of at least 80 characters; 145 of these sections
are in the 22 files that changed. The sample is all 145, plus 75 of the other
195, so that enough answers may have gone out of date. The script mixes them and
does not say which is which.

One question is written for each section from the old version alone: one fact a
reader could act on, with the exact quote that answers it. A section that states
no such fact is skipped and recorded.

## The right result

Each question gets `current`, `outdated`, `gone` or `unsure`, as defined in the
first trial.

In the first trial, changed quotes were the first place to look, which favoured
rules that compare text. This time every question is judged the same way, from a
sheet that shows the question, the old answer and the passages of the new version
that best match them. The sheet doesn't say whether the file, section or quote
changed. Where the passages don't settle it, the new version is searched further.

The results are committed before any rule or the check is run on this data.

## Methods

- **Simple rule:** the quote is no longer in its file, ignoring white space.
- **The check:** the label is not stable, or evidence was lost or outdated.
- Five results differ, and file changed, as in the first trial.

Search losses are counted on their own: answers that are still right, whose
quote was in the first five results of the old version and is not in those of
the new one. Each is read by hand.

## What decides

| Part | Worth keeping if |
| --- | --- |
| Section labels | They find at least 90% of outdated answers **and** at least 10 percentage points more than the simple rule, with at most 5 more false alarms for each extra one found |
| Asking the application | At least 5 search losses are confirmed by hand, and at least 90% of those reported are real |

- **Both pass:** keep the tool as designed.
- **Only the application part passes:** make the simple rule the default and build the tool around search losses.
- **Only the labels pass:** drop the application part from the first version.
- **Neither passes:** stop building, and offer the simple rule as a small script.

With fewer than 20 outdated answers, the decision about labels is inconclusive.
False-alarm rates are also given separately for changed and unchanged files,
because the sample holds more changed files than the documents do.

Nothing is tuned on this data.

## Known limits

- Claude built the tool and also writes the questions and the results. Hiding
  what changed makes this fairer, but it is not an independent reviewer.
- Same maintainer as the first trial, and two weeks of changes.
