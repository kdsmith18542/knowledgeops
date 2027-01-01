# Results of the first trial

Run on 31 December 2026 on the 140 held-out questions, after the questions, the
right results and the scoring were committed ([protocol](PROTOCOL.md)).

**The trial is inconclusive.** Only 13 held-out answers went out of date, and the
protocol asks for at least 20. The other marks were met: the check flagged all
13, and 21% of the answers that were still right were flagged too.

| Method | Outdated found | False alarms |
| --- | --- | --- |
| The check: label not stable, or evidence lost or outdated | 13 of 13 | 26 of 125 (21%) |
| The five results differ | 13 of 13 | 119 of 125 (95%) |
| The file changed | 13 of 13 | 74 of 125 (59%) |
| The quoted text changed | 12 of 13 | 0 of 125 (0%) |
| The check, plus stable tests with new text to review | 13 of 13 | 98 of 125 (78%) |

One more answer was gone and one was unsure; the check flagged both.

| Part | Outdated found | False alarms |
| --- | --- | --- |
| First 90 | 7 of 7 | 14 of 81 (17%) |
| Extra 50 | 6 of 6 | 12 of 44 (27%) |
| Practice questions (30), not counted | 2 of 3 | 4 of 25 (16%) |

## What we learned

- **A simpler rule did almost as well.** Asking only whether the quoted text
  changed found 12 of 13 with no false alarms. It missed an answer that changed in
  another file while its own quote stayed. Of
  the check's 26 false alarms, 20 come from edits elsewhere in the same section,
  and 6 are the search losses described below. The report should put changed quotes first.
- **The document comparison found every outdated answer.** Asking the search
  application added none.
- **Asking the application found a different problem.** Six answers that are still
  right dropped out of the first five results, because new text now ranks above
  them. All six were read by hand and are real; they now rank 6, 6, 6, 7, 9 and
  25. Recall on 105 stable tests fell from 67.6% to 61.9% (95% interval of the
  drop: 1.9 to 10.5 points), so the check failed this update.
- **“New text to review” is too noisy.** It appeared for 78 of 105 stable tests.
- **One practice answer was missed** (`dev-023`): its page did not change, but
  other pages now say the opposite.

## Made-up change

With the old index standing in for the new one, the check reported outdated text
on 102 of 140 tests. It still ended as incomplete, not failed, because outdated
text only fails a check on tests marked critical and this suite has none. That
rule needs another look.

## Limits

- Claude wrote the code, the questions and the right results. A person has not
  checked them yet.
- Outdated answers were looked for by reading the places where a quote was gone
  and searching the changed text for each topic. An outdated answer that both
  missed would count as current here. This favours every method that compares text.
- One project, one author and eight days of changes.

## Repeating it

QuiltMesh's Markdown files at the two commits in the protocol, and
[Samay](https://github.com/kdsmith18542/samay) at
`758ef5acefac8c3457523bd0dd7bf2f681b3b4dd` with its built-in embedder and no model:

```sh
python3 run.py KNOWLEDGEOPS SAMAY OLD_DOCS NEW_DOCS WORK held-out
python3 score.py OLD_DOCS NEW_DOCS WORK/held-out held-out
```
