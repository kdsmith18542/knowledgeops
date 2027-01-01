using KnowledgeOps.Core;

namespace KnowledgeOps.UnitTests;

public sealed class EvaluationTests : IDisposable
{
    readonly Folders folders = new();

    public void Dispose() => folders.Dispose();

    const string Kept = "The pump must be cleaned every thirty days.";
    const string OldLimit = "The highest safe temperature is 90 degrees.";
    const string NewLimit = "The highest safe temperature is 95 degrees.";
    const string Fresh = "Pumps sold after May clean themselves every night.";
    const string Secret = "The supplier price is four hundred per unit.";

    static readonly RetrievedText[] nothing = [];

    static RetrievedText[] Results(params string[] texts) => texts.Select((t, i) => new RetrievedText(i + 1, t, "a.md")).ToArray();

    static QueryCase Case(string heading, string quote, bool critical = false) => new()
    {
        QueryCaseId = "q",
        Question = "?",
        ConfirmedBy = "someone",
        Critical = critical,
        EvidenceAnchors = [new() { Document = "a.md", HeadingPath = [heading], Quote = quote }],
    };

    static QueryCase Permission(string? quote = Secret, string? persona = "guest") =>
        new() { QueryCaseId = "q", Question = "?", Persona = persona, Forbidden = [new() { Document = "secret.md", Quote = quote }] };

    Evaluation Evaluate(QueryCase test, RetrievedText[]? old, RetrievedText[]? @new, bool supportsPersona = true)
    {
        var a = folders.Read("old", ("a.md", $"# Keep\n{Kept}\n# Limit\n{OldLimit}\n"), ("secret.md", Secret));
        var b = folders.Read("new", ("a.md", $"# Keep\n{Kept}\n# Limit\n{NewLimit}\n"), ("b.md", $"# News\n{Fresh}\n"), ("secret.md", Secret));
        var alignment = new Alignment(a, b);
        var labels = LabelMatcher.Match(new Suite("", [test]), a, b, alignment);
        return Evaluator.Evaluate(alignment, labels, [Response(DocumentVersion.Old, old), Response(DocumentVersion.New, @new)], new SourceText(a, b), 5, supportsPersona, new Thresholds());

        TargetResponse Response(DocumentVersion version, RetrievedText[]? results) => new()
        {
            QueryCaseId = test.QueryCaseId,
            Question = test.Question,
            DocumentVersion = version,
            Status = results is null ? ResponseStatus.Failed : ResponseStatus.Ok,
            Error = results is null ? "broken" : null,
            Results = results ?? [],
        };
    }

    static GateResult Gate(Evaluation evaluation, string id) => evaluation.Gates.Single(g => g.Id == id).Result;

    [Fact]
    public void Unchanged_evidence_found_twice_passes()
    {
        var evaluation = Evaluate(Case("Keep", Kept, critical: true), Results(Kept), Results("# Keep\n\n" + Kept));
        Assert.Empty(evaluation.Findings);
        Assert.Equal(Outcome.Pass, evaluation.Outcome);
        Assert.Equal((1, 1.0, 1.0), (evaluation.Comparison.Tests, evaluation.Comparison.OldRecall, evaluation.Comparison.NewRecall));
    }

    [Theory]
    [InlineData(true, Outcome.Fail)]
    [InlineData(false, Outcome.Fail)] // One test of one is a drop of 100%, so the recall gate fails.
    public void Lost_evidence_is_reported(bool critical, Outcome outcome)
    {
        var evaluation = Evaluate(Case("Keep", Kept, critical), Results(Kept), Results(NewLimit));
        var lost = Assert.Single(evaluation.Findings, f => f.Type == FindingType.LostEvidence);
        Assert.Equal((1, null), (lost.OldRank, lost.NewRank));
        Assert.Equal(critical ? GateResult.Failed : GateResult.Passed, Gate(evaluation, "critical_evidence_lost"));
        Assert.Equal(outcome, evaluation.Outcome);
    }

    [Fact]
    public void Evidence_that_was_never_found_is_not_lost() =>
        Assert.DoesNotContain(Evaluate(Case("Keep", Kept), nothing, nothing).Findings, f => f.Type == FindingType.LostEvidence);

    [Fact]
    public void Evidence_past_the_limit_is_lost() =>
        Assert.Contains(Evaluate(Case("Keep", Kept), Results(Kept), Results("1", "2", "3", "4", "5", Kept)).Findings, f => f.Type == FindingType.LostEvidence);

    [Fact]
    public void The_same_words_in_another_document_are_not_the_evidence() =>
        Assert.Contains(Evaluate(Case("Keep", Kept), Results(Kept), [new(1, Kept, "other.md")]).Findings, f => f.Type == FindingType.LostEvidence);

    [Theory]
    [InlineData(OldLimit, true)]
    [InlineData("File: a.md\n" + OldLimit, true)] // A line added by the application does not hide the old text.
    [InlineData(NewLimit, false)]
    [InlineData(Kept, false)] // In both versions, so never outdated.
    public void Outdated_evidence_is_text_only_in_the_old_version(string returned, bool outdated)
    {
        var evaluation = Evaluate(Case("Keep", Kept, critical: true), Results(Kept), Results(Kept, returned));
        Assert.Equal(outdated, evaluation.Findings.Any(f => f.Type == FindingType.OutdatedEvidence));
        Assert.Equal(outdated ? GateResult.Failed : GateResult.Passed, Gate(evaluation, "critical_outdated_evidence"));
    }

    [Fact]
    public void Old_text_from_the_old_version_is_fine() =>
        Assert.DoesNotContain(Evaluate(Case("Limit", OldLimit), Results(OldLimit), Results(NewLimit)).Findings, f => f.Type == FindingType.OutdatedEvidence);

    [Fact]
    public void New_text_on_a_stable_test_is_shown_for_review()
    {
        var found = Assert.Single(Evaluate(Case("Keep", Kept), Results(Kept), [.. Results(Kept), new(2, Fresh, "b.md")]).Findings);
        Assert.Equal((FindingType.NewEvidence, 2, Fresh), (found.Type, found.NewRank, found.Text));
        Assert.Empty(Evaluate(Case("Keep", Kept), Results(Kept), Results(Kept, Secret)).Findings);
    }

    [Fact]
    public void Text_from_neither_version_is_reported()
    {
        Assert.Equal(FindingType.UnmatchedText, Assert.Single(Evaluate(Case("Keep", Kept), Results(Kept), Results(Kept, "Something nobody ever wrote down.")).Findings).Type);
        Assert.Empty(Evaluate(Case("Keep", Kept), Results(Kept), Results("An introduction by the application\n" + Kept)).Findings);
    }

    [Fact]
    public void A_changed_label_is_not_scored_and_makes_the_check_incomplete()
    {
        var evaluation = Evaluate(Case("Limit", OldLimit), Results(OldLimit), Results(NewLimit));
        Assert.Equal((null, null), (evaluation.Tests[0].OldRecall, evaluation.Tests[0].NewRecall));
        Assert.Equal((0, Outcome.Incomplete), (evaluation.Comparison.Tests, evaluation.Outcome));
    }

    [Theory]
    [InlineData(Secret, Secret, "secret.md", true)]
    [InlineData(Secret, Secret, null, true)]
    [InlineData(null, "another part of it", "secret.md", true)]
    [InlineData(null, Secret, null, true)] // With no document name, the text shows where it is from.
    [InlineData(null, Kept, null, false)]
    [InlineData(Secret, Kept, "a.md", false)]
    public void A_persona_must_not_receive_forbidden_text(string? forbidden, string returned, string? document, bool leak)
    {
        var evaluation = Evaluate(Permission(forbidden), nothing, [new(1, returned, document)]);
        Assert.Equal(leak, evaluation.Findings.Any(f => f.Type == FindingType.PermissionLeak));
        Assert.Equal(leak ? Outcome.Fail : Outcome.Pass, evaluation.Outcome);
    }

    [Fact]
    public void A_leak_in_the_old_version_is_reported_but_does_not_block_the_update()
    {
        var evaluation = Evaluate(Permission(), Results(Secret), nothing);
        Assert.Equal(DocumentVersion.Old, Assert.Single(evaluation.Findings).Version);
        Assert.Equal(Outcome.Pass, evaluation.Outcome);
    }

    [Fact]
    public void A_permission_test_that_can_not_run_is_never_a_pass()
    {
        Assert.Equal(Outcome.Incomplete, Evaluate(Permission(), nothing, nothing, supportsPersona: false).Outcome);
        Assert.Equal(Outcome.Incomplete, Evaluate(Permission(persona: null), nothing, nothing).Outcome);
    }

    [Theory]
    [InlineData(true, false)]
    [InlineData(false, true)]
    public void A_failed_response_makes_the_check_incomplete(bool oldFails, bool newFails)
    {
        var evaluation = Evaluate(Case("Keep", Kept), oldFails ? null : Results(Kept), newFails ? null : Results(Kept));
        Assert.Equal((Outcome.Incomplete, GateResult.Incomplete), (evaluation.Outcome, Gate(evaluation, "tests_not_run")));
        Assert.Empty(evaluation.Findings);
    }

    [Fact]
    public void A_leak_is_found_even_when_the_other_response_failed() =>
        Assert.Equal(Outcome.Fail, Evaluate(Permission(), null, Results(Secret)).Outcome);

    [Fact]
    public void Changed_sections_without_a_test_are_listed()
    {
        Assert.Equal(["Limit", "News"], Evaluate(Case("Keep", Kept), nothing, nothing).Uncovered.Select(c => c.New!.Heading).Order());
        Assert.Equal(["News"], Evaluate(Case("Limit", OldLimit), nothing, nothing).Uncovered.Select(c => c.New!.Heading));
    }

    [Fact]
    public void The_interval_is_repeatable_and_draws_whole_sections()
    {
        var same = Enumerable.Range(0, 40).Select(i => ("one", i % 2.0)).ToList();
        Assert.Equal((0.5, 0.5), Statistics.Interval(same));
        var separate = Enumerable.Range(0, 40).Select(i => (i.ToString(), i % 2.0)).ToList();
        var (low, high) = Statistics.Interval(separate);
        Assert.InRange(low, 0.3, 0.4);
        Assert.InRange(high, 0.6, 0.7);
        Assert.Equal((low, high), Statistics.Interval(separate));
    }
}
