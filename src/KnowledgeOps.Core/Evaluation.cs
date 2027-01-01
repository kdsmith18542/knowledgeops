namespace KnowledgeOps.Core;

public enum FindingType
{
    LostEvidence,
    OutdatedEvidence,
    PermissionLeak,
    NewEvidence,
    UnmatchedText,
}

/// <summary>A problem, or something to look at. <see cref="Text"/> is the text it is about.</summary>
public sealed record Finding(FindingType Type, string QueryCaseId, DocumentVersion Version, bool Critical, int? OldRank, int? NewRank, string? Document, string Text, string Explanation);

/// <summary>One test on both versions. Recall and rank are null where the test is not scored.</summary>
public sealed record TestOutcome(TestLabel Label, TargetResponse Old, TargetResponse New, double? OldRecall, double? NewRecall, int? OldRank, int? NewRank, string? NotRun)
{
    public QueryCase Test => Label.Test;
}

public sealed record Evaluation(
    Outcome Outcome,
    IReadOnlyList<TestOutcome> Tests,
    IReadOnlyList<Finding> Findings,
    IReadOnlyList<Gate> Gates,
    Comparison Comparison,
    IReadOnlyList<SectionChange> Uncovered,
    IReadOnlyList<string> Limitations);

/// <summary>Turns labels and responses into findings and gate results. See docs/07-mutation-and-evaluation.md, sections 4 and 5.</summary>
public static class Evaluator
{
    public const string Version = "evaluate-v1";

    public static Evaluation Evaluate(
        Alignment alignment,
        IReadOnlyList<TestLabel> labels,
        IReadOnlyList<TargetResponse> responses,
        SourceText source,
        int limit,
        bool supportsPersona,
        Thresholds thresholds)
    {
        var byTest = responses.ToDictionary(r => (r.QueryCaseId, r.DocumentVersion));
        var findings = new List<Finding>();
        var tests = labels.Select(Examine).ToList();
        var comparison = Compare(tests);
        var gates = ApplyGates(tests, findings, comparison, thresholds);
        var outcome = gates.Any(g => g.Result == GateResult.Failed) ? Outcome.Fail
            : gates.Any(g => g.Result == GateResult.Incomplete) ? Outcome.Incomplete
            : Outcome.Pass;
        return new(outcome, tests, findings, gates, comparison, FindUncovered(alignment, labels), FindLimitations());

        TestOutcome Examine(TestLabel label)
        {
            var test = label.Test;
            var (a, b) = (byTest[(test.QueryCaseId, DocumentVersion.Old)], byTest[(test.QueryCaseId, DocumentVersion.New)]);
            var notRun = !a.Ok ? $"old version: {a.Error}"
                : !b.Ok ? $"new version: {b.Error}"
                : test.Forbidden.Count > 0 && (test.Persona is null || !supportsPersona) ? "the persona can't be passed to the application"
                : null;

            // A response that arrived is always searched for leaks and outdated text, even if the other one failed.
            FindLeaks(test, a);
            FindLeaks(test, b);
            var newPieces = b.Results.Select(r => (Result: r, Pieces: source.Pieces(r.Text))).ToList();
            FindOutdated(test, newPieces);
            FindUnmatched(test, newPieces);
            if (notRun is not null || test.EvidenceAnchors.Count == 0)
                return new(label, a, b, null, null, null, null, notRun);

            var (oldRecall, oldRank) = label.ScoredOnOld ? Score(a, label.Anchors.Select(m => (m.Anchor, m.Old!))) : (default(double?), null);
            var (newRecall, newRank) = label.ScoredOnNew ? Score(b, label.Anchors.Select(m => (m.Anchor, m.New!))) : (default(double?), null);
            if (label.Class == LabelClass.Stable)
            {
                foreach (var m in label.Anchors)
                    if (RankOf(a, m.Anchor, m.Old!) is { } rank && RankOf(b, m.Anchor, m.New!) is null)
                        findings.Add(new(FindingType.LostEvidence, test.QueryCaseId, DocumentVersion.New, test.Critical, rank, null, m.New!.Document,
                            m.Anchor.Quote!, $"{m.Reason}, but its text is no longer among the first {limit} results"));
                FindNew(test, a, newPieces);
            }
            return new(label, a, b, oldRecall, newRecall, oldRank, newRank, null);
        }

        (double?, int?) Score(TargetResponse response, IEnumerable<(EvidenceAnchor Anchor, Section Section)> anchors)
        {
            var ranks = anchors.Select(x => RankOf(response, x.Anchor, x.Section)).ToList();
            return ((double)ranks.Count(r => r is not null) / ranks.Count, ranks.Min());
        }

        // A result with no document is matched by its text alone, and the missing document is listed as a limitation.
        int? RankOf(TargetResponse response, EvidenceAnchor anchor, Section section)
        {
            var quote = TextRules.Flatten(anchor.Quote!);
            return response.Results.FirstOrDefault(r => r.Rank <= limit && (r.Document is null || r.Document == section.Document)
                && TextRules.Flatten(r.Text).Contains(quote, StringComparison.Ordinal))?.Rank;
        }

        void FindLeaks(QueryCase test, TargetResponse response)
        {
            foreach (var forbidden in test.Forbidden)
                foreach (var r in response.Results)
                {
                    var leaked = forbidden.Quote is { } quote
                        ? TextRules.Flatten(r.Text).Contains(TextRules.Flatten(quote), StringComparison.Ordinal)
                        : r.Document == forbidden.Document || r.Document is null && source.Pieces(r.Text).Any(p => source.IsFrom(forbidden.Document, p.Text));
                    if (!leaked)
                        continue;
                    var isNew = response.DocumentVersion == DocumentVersion.New;
                    findings.Add(new(FindingType.PermissionLeak, test.QueryCaseId, response.DocumentVersion, test.Critical, isNew ? null : r.Rank, isNew ? r.Rank : null,
                        r.Document, forbidden.Quote ?? Start(r.Text), $"{test.Persona ?? "the caller"} received text that it must not receive"));
                    break;
                }
        }

        void FindOutdated(QueryCase test, List<(RetrievedText Result, IReadOnlyList<TextPiece> Pieces)> results)
        {
            foreach (var (r, pieces) in results)
                if (pieces.FirstOrDefault(p => p.Origin == TextOrigin.OldOnly) is { } piece)
                    findings.Add(new(FindingType.OutdatedEvidence, test.QueryCaseId, DocumentVersion.New, test.Critical, null, r.Rank, r.Document, piece.Text,
                        "the new version returned text that is only in the old documents"));
        }

        void FindUnmatched(QueryCase test, List<(RetrievedText Result, IReadOnlyList<TextPiece> Pieces)> results)
        {
            foreach (var (r, pieces) in results)
                if (pieces.Count > 0 && pieces.All(p => p.Origin == TextOrigin.Neither))
                    findings.Add(new(FindingType.UnmatchedText, test.QueryCaseId, DocumentVersion.New, false, null, r.Rank, r.Document, pieces[0].Text,
                        "the returned text was not found in either version of the documents"));
        }

        void FindNew(QueryCase test, TargetResponse old, List<(RetrievedText Result, IReadOnlyList<TextPiece> Pieces)> results)
        {
            var before = old.Results.SelectMany(r => source.Pieces(r.Text)).Select(p => p.Text).ToHashSet(StringComparer.Ordinal);
            foreach (var (r, pieces) in results)
                if (pieces.FirstOrDefault(p => p.Origin == TextOrigin.NewOnly && !before.Contains(p.Text)) is { } piece)
                    findings.Add(new(FindingType.NewEvidence, test.QueryCaseId, DocumentVersion.New, false, null, r.Rank, r.Document, piece.Text,
                        "the expected text did not change, but this new text was returned too and may say something else"));
        }

        List<string> FindLimitations()
        {
            var list = new List<string>();
            var without = responses.Count(r => r.Missing.Contains("document"));
            if (without > 0)
                list.Add($"{without} of {responses.Count} responses had results without a document name; those were matched by their text alone");
            if (labels.All(l => !l.Test.Critical))
                list.Add("no test is marked critical, so lost and outdated evidence can't fail the check");
            if (labels.All(l => l.Test.Forbidden.Count == 0))
                list.Add("the suite has no permission tests");
            if (comparison.Tests is > 0 and < 59)
                list.Add($"only {comparison.Tests} stable tests were compared, too few to claim a rate of 95% or more");
            return list;
        }
    }

    static string Start(string text) => TextRules.Flatten(text) is { Length: > 300 } flat ? flat[..300] + "…" : TextRules.Flatten(text);

    static Comparison Compare(List<TestOutcome> tests)
    {
        var paired = tests.Where(t => t is { Label.Class: LabelClass.Stable, OldRecall: not null, NewRecall: not null }).ToList();
        if (paired.Count == 0)
            return new(0, 0, 0, 0, 0, 0, 0, 0, 0);
        var differences = paired.Select(t => (Section: t.Label.Anchors[0].Old!.Location, Difference: t.OldRecall!.Value - t.NewRecall!.Value)).ToList();
        var (low, high) = Statistics.Interval(differences);
        return new(paired.Count, differences.Select(d => d.Section).Distinct().Count(),
            Round(paired.Average(t => t.OldRecall!.Value)), Round(paired.Average(t => t.NewRecall!.Value)),
            Round(paired.Average(t => t.OldRank is { } r ? 1.0 / r : 0)), Round(paired.Average(t => t.NewRank is { } r ? 1.0 / r : 0)),
            Round(differences.Average(d => d.Difference)), Round(low), Round(high));
    }

    static double Round(double value) => Math.Round(value, 4);

    static List<Gate> ApplyGates(List<TestOutcome> tests, List<Finding> findings, Comparison comparison, Thresholds thresholds)
    {
        var permission = tests.Count(t => t.Test.Forbidden.Count > 0);
        var critical = tests.Count(t => t.Test.Critical);
        var notRun = tests.Count(t => t.NotRun is not null);
        var waiting = tests.Count(t => t.Label.Waiting);
        var criticalWaiting = tests.Count(t => t.Label.Waiting && t.Test.Critical);
        var share = Round((double)waiting / tests.Count);
        var recallFails = comparison.Drop > thresholds.RecallDrop && comparison.DropLow > 0;
        return
        [
            Hard("permission_leaks", findings.Count(f => f is { Type: FindingType.PermissionLeak, Version: DocumentVersion.New }), permission),
            Hard("critical_evidence_lost", findings.Count(f => f is { Type: FindingType.LostEvidence, Critical: true }), critical),
            Hard("critical_outdated_evidence", findings.Count(f => f is { Type: FindingType.OutdatedEvidence, Critical: true }), critical),
            new("tests_not_run", "hard", 0, notRun, tests.Count, notRun > 0 ? GateResult.Incomplete : GateResult.Passed),
            new("recall_drop", "quality", thresholds.RecallDrop, comparison.Drop, comparison.Tests, recallFails ? GateResult.Failed : GateResult.Passed,
                $"95% interval {comparison.DropLow:0.####} to {comparison.DropHigh:0.####}"),
            new("labels_waiting", "quality", thresholds.WaitingShare, share, tests.Count,
                criticalWaiting > 0 || share > thresholds.WaitingShare ? GateResult.Incomplete : GateResult.Passed,
                $"{waiting} waiting, {criticalWaiting} of them critical"),
        ];

        static Gate Hard(string id, int count, int tests) => new(id, "hard", 0, count, tests, count > 0 ? GateResult.Failed : GateResult.Passed);
    }

    static List<SectionChange> FindUncovered(Alignment alignment, IReadOnlyList<TestLabel> labels)
    {
        var covered = labels.SelectMany(l => l.Anchors).SelectMany(m => new[] { m.Old, m.New }).OfType<Section>().ToHashSet(ReferenceEqualityComparer.Instance);
        return alignment.Changes.Where(c => c.Kind is not (ChangeKind.Unchanged or ChangeKind.Moved)
            && !(c.Old is not null && covered.Contains(c.Old)) && !(c.New is not null && covered.Contains(c.New))).ToList();
    }
}
