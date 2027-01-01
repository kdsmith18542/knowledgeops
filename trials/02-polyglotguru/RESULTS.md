# Results of the second trial

Run on 31 December 2026 on 220 questions, after the plan, the questions, the
right results and the scripts were committed ([plan](PROTOCOL.md)).

**The check did not earn its place.** The simple rule, "is the quoted text still
in its file?", found almost as many outdated answers with far fewer false alarms,
and about half of the search losses reported were not real.

Formally, the decision about labels is inconclusive: 18 answers were outdated and
the plan asks for 20. Two more could not have changed it, because finding both
would make 15 of 20, and the mark is 90%.

| Method | Outdated found | False alarms |
| --- | --- | --- |
| Simple rule: the quote is gone from its file | 11 of 18 (61%) | 2 of 202 (1%) |
| The check: label not stable, or evidence lost or outdated | 13 of 18 (72%) | 54 of 202 (27%) |
| The five results differ | 17 of 18 (94%) | 192 of 202 (95%) |
| The file changed | 16 of 18 (89%) | 129 of 202 (64%) |

| Part | Mark | Result | |
| --- | --- | --- | --- |
| Labels | find at least 90% | 72% | not met |
| | at least 10 points more than the simple rule | 11 points | met |
| | at most 5 more false alarms for each extra one found | 26 | not met |
| Asking the application | at least 5 real losses | 13 | met |
| | at least 90% of reported losses are real | 13 of 25 (52%) | not met |

False alarms in the 22 changed files: simple rule 2 of 129, check 49 of 129. In
the other files: 0 of 73 and 5 of 73.

## What we learned

- **No method here is a safety net.** The simple rule missed 7 outdated answers
  and the check missed 5 of the same 7. In all 7 the quoted words stayed the same,
  and another page or another part of the page made them wrong. `q-014` is
  one: the audit page still says twelve files, and the contracts page now says
  eighteen. Comparing text can't see that.
- **The two extra answers were expensive.** Labels found `q-014` and `q-112`
  because something else in the same section was edited. The same signal raised
  52 more false alarms.
- **Search really did get worse.** Recall on the 169 stable tests fell from 67.5%
  to 58.0% (95% interval of the drop: 5.3 to 14.2 points) as the documents grew
  from 65 files to 95. The overall number is sound, but the list of single losses
  isn't: in 12 of 25, another returned passage still gives the answer
  ([each one](losses.tsv)). The check's own report lists 16 of the 25, and 9 of
  those are real.

## Limits

- Claude built the tool, wrote the questions and decided the right results. A
  person has not checked them yet.
- A loss counts as real here when none of the five new passages gives the answer.
  The plan said only that each would be read by hand, so this was settled while
  reading. The first trial counted a loss when the quote's own passage had dropped
  out.
- Two outdated answers, `q-025` and `q-048`, were already wrong in the old version.
  Without them the simple rule finds 11 of 16 and the check 13 of 16, and the
  same marks are missed.
- While `q-025` was being decided, the old version of one other page was seen. That
  page had not changed, and the result follows from the new version alone.
- The first attempt stopped before asking any question, because the program was
  built for a .NET version this computer doesn't have. `run.py` now reports that
  kind of failure.
- Two projects by one maintainer, and two weeks of changes.

## Repeating it

Polyglot.Guru's Markdown files and Samay at the commits in the plan:

```sh
python3 run.py KNOWLEDGEOPS SAMAY OLD_DOCS NEW_DOCS WORK
python3 score.py OLD_DOCS NEW_DOCS WORK/check
```
