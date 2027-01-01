# History: former RAG release-check work

KnowledgeOps originally specified and prototyped a release check for RAG
document updates (`knowledgeops check`). It was stopped after two trials on real
document revisions:

- Trial 1 (QuiltMesh, 140 held-out questions): 13 outdated answers, below the
  20 needed for a decision; the simple quote rule found 12 of 13 with 0 false
  alarms.
- Trial 2 (Polyglot.Guru, 220 questions): the simple rule `is the quoted text
  still in its file?` found 11/18 outdated answers with 2/202 false alarms; the
  full check found 13/18 with 54/202 false alarms. The check did not earn its
  place.

The former specification pack, .NET check command and trial files are preserved
in Git history before the pivot commit (tree at
[`88c1942`](https://github.com/kdsmith18542/knowledgeops/tree/88c1942)). They
are not active code or current design documentation.
