# Checking an update

You need the old and new documents in two folders, a file with tests, and a file
that says how to ask your application.

```sh
knowledgeops check --old docs-old --new docs-new --suite tests.jsonl --target app.json --out result
```

Every question is asked twice: once against an index of the old documents and
once against an index of the new ones. Build the two indexes yourself. The check
never changes your live one.

## Tests

One test per line, written from the old documents:

```json
{"query_case_id": "q1", "question": "How hot may the pump get?", "critical": true, "confirmed_by": "sam", "expected_answer": "90 °C", "evidence_anchors": [{"document": "pump.md", "heading_path": ["Pump", "Limits"], "quote": "must stay below 90 °C"}]}
```

- `quote` is text that answers the question, copied from the section named by
  `document` and `heading_path`.
- A test without `confirmed_by` is never scored.
- `critical` tests fail the check when their text is lost or outdated. Other
  tests only add a finding.
- For a permission test, give a `persona` and list what it must not receive in
  `forbidden`: a `document`, with or without a `quote`.

`knowledgeops sections DIR` lists the sections of a folder.

## Your application

### A local command

```json
{
  "adapter": "command",
  "version": "my-search 1.4",
  "limit": 5,
  "command": ["my-search", "--db", "{db}", "--top", "{limit}", "--json", "{question}"],
  "old": { "db": "old.db" },
  "new": { "db": "new.db" },
  "response": { "results": "hits", "text": "content", "document": "path" }
}
```

The program is started without a shell. `{question}`, `{persona}`, `{version}`
(`old` or `new`) and `{limit}` are filled in, as are your own names from `old`
and `new`.

`response` says where the results are in the JSON that comes back. Use dots for
nested names (`record.title`), and leave `results` out if the whole answer is a
list. If the document name has more in it, `document_pattern` is a regular
expression whose first group is the path.

### HTTP

```json
{
  "adapter": "http",
  "url": "http://localhost:8080/{version}/search",
  "body": { "query": "{question}", "user": "{persona}", "top": "{limit}" },
  "headers_from_environment": { "Authorization": "MY_SEARCH_TOKEN" },
  "response": { "results": "results", "text": "text", "document": "source" }
}
```

Header values come from environment variables, so no secret is in the file.
Redirects are not followed.

### Saved responses and the built-in search

`{ "adapter": "saved", "file": "result/responses.jsonl" }` repeats a check
without asking the application again. `{ "adapter": "bm25" }` is a small keyword
search for trying the command out.

A question may take 30 seconds (`timeout_seconds`) and return 4 MiB
(`max_response_bytes`).

## The result

| Exit code | Result | Meaning |
| --- | --- | --- |
| 0 | pass | Every check ran and passed |
| 1 | fail | A critical test lost its text or got outdated text, a persona received forbidden text, or recall dropped |
| 2 | incomplete | A question could not be asked, or too many labels need review |
| 3 | error | The check could not finish |

The output folder has `report.md` to read, `check-result.json` with every test
and finding, `responses.jsonl` with what the application returned, and
`manifest.json` with what was checked. They contain text from your documents.

Look at these parts of the report first:

- **Lost evidence:** the text did not change, but the application no longer finds it.
- **Outdated evidence:** the application returned text that is only in the old documents.
- **Answers whose text changed:** the quoted text is gone or different, so the expected answer may be wrong now.
- **Answers with edits nearby:** the quoted text is still there, but something else in its section changed.
- **New text to review:** the expected text is the same, but new text was returned beside it and may contradict it.

The check looks at what the application found. It does not judge the answer that
a model writes from it.
