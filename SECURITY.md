# Security policy

## Reporting a vulnerability

Please do not report a vulnerability in a public issue, pull request or
discussion. [Report it privately on GitHub](https://github.com/kdsmith18542/knowledgeops/security/advisories/new)
instead. Include the affected revision or document, reproduction details and
the potential impact.

Do not include real credentials, private source code, customer data or active
attack payloads. Use minimal examples and describe the impact instead.

## Current scope

The repository currently contains the KnowledgeOps specification pack (0.2.0),
repository documentation and CI checks; there is no runnable platform yet.
Useful reports at this stage include:

- accidentally committed secrets or private data
- unsafe guidance in the security, egress, worker-isolation, deletion or
  release-gate specifications
- broken repository checks or CI workflows that could be bypassed
- misleading claims about implemented or verified behavior

Once implementation begins, the security objectives and release gates in
[docs/09-security-and-privacy.md](docs/09-security-and-privacy.md) define the
intended product boundary. Report issues that violate those controls, including
authorization or tenant leaks, untrusted-content instruction injection,
unauthorized provider egress, evidence-integrity failures, missing deletion
propagation and release-manifest mismatches.

## Known limits

- This is a pre-implementation specification repository; no security guarantee
  or production readiness is claimed.
- Specification examples are illustrative, not frozen schemas or deployable
  configurations.
- Model outputs and static findings are candidate data, not verified truth.
- The platform is not a DLP system, secure enclave or proof that an LLM answer
  is truthful; see the non-goals in
  [docs/09-security-and-privacy.md](docs/09-security-and-privacy.md).

## Supported versions

There are no released versions yet. Security fixes apply to the current `main`
revision and the latest specification pack until versioned releases begin.
