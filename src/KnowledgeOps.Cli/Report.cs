using System.Globalization;
using System.Text;
using System.Text.Json;
using KnowledgeOps.Core;

namespace KnowledgeOps.Cli;

/// <summary>The report for people. Document text and responses are untrusted, so they only ever appear as code.</summary>
public static class Report
{
    const int MaxPerList = 50, MaxText = 1200;

    static readonly (FindingType Type, string Title)[] problems =
    [
        (FindingType.PermissionLeak, "Permission leaks"),
        (FindingType.LostEvidence, "Lost evidence"),
        (FindingType.OutdatedEvidence, "Outdated evidence"),
    ];

    static readonly Dictionary<string, string> gateNames = new()
    {
        ["permission_leaks"] = "Permission leaks",
        ["critical_evidence_lost"] = "Critical tests that lost evidence",
        ["critical_outdated_evidence"] = "Critical tests with outdated evidence",
        ["tests_not_run"] = "Tests not run",
        ["recall_drop"] = "Drop in recall on stable tests",
        ["labels_waiting"] = "Share of labels to review",
    };

    public static SortedDictionary<string, int> Counts(Evaluation evaluation)
    {
        var counts = new SortedDictionary<string, int>(StringComparer.Ordinal);
        foreach (var label in Enum.GetValues<LabelClass>())
            counts[JsonNamingPolicy.SnakeCaseLower.ConvertName(label.ToString())] = evaluation.Tests.Count(t => t.Test.EvidenceAnchors.Count > 0 && t.Label.Class == label);
        counts["permission"] = evaluation.Tests.Count(t => t.Test.Forbidden.Count > 0);
        counts["not_run"] = evaluation.Tests.Count(t => t.NotRun is not null);
        return counts;
    }

    public static void Summary(Evaluation evaluation, TextWriter output)
    {
        output.WriteLine($"Result: {Name(evaluation.Outcome)}");
        foreach (var gate in evaluation.Gates)
            output.WriteLine($"  {Name(gate.Result),-11}{gateNames[gate.Id]}: {Number(gate.Value)}{(gate.Detail is null ? "" : $" ({gate.Detail})")}");
        foreach (var (type, title) in problems)
            output.WriteLine($"{title}: {evaluation.Findings.Count(f => f.Type == type)}");
        var waiting = Waiting(evaluation);
        output.WriteLine($"Answers whose text changed: {waiting.Count(t => !QuoteKept(t))}");
        output.WriteLine($"Answers with edits nearby: {waiting.Count(QuoteKept)}");
        output.WriteLine($"Stable tests with new text to review: {evaluation.Findings.Where(f => f.Type == FindingType.NewEvidence).Select(f => f.QueryCaseId).Distinct().Count()}");
    }

    public static string Write(Evaluation evaluation, string releaseId, ITarget target)
    {
        var text = new StringBuilder();
        var waiting = Waiting(evaluation);
        Line($"# Update check: {Name(evaluation.Outcome)}");
        Line();
        Line($"Release `{releaseId}`, {evaluation.Tests.Count} tests, application `{Inline(target.Version ?? target.Adapter)}`, first {target.Limit} results.");
        Line();
        Line("| Gate | Result | Value | Limit | Tests |");
        Line("| --- | --- | --- | --- | --- |");
        foreach (var g in evaluation.Gates)
            Line($"| {gateNames[g.Id]} | {Name(g.Result)} | {Number(g.Value)}{(g.Detail is null ? "" : $" ({g.Detail})")} | {Number(g.Threshold)} | {g.Tests} |");
        Line();
        var c = evaluation.Comparison;
        if (c.Tests > 0)
            Line($"On {c.Tests} stable tests from {c.Sections} sections, recall went from {Number(c.OldRecall)} to {Number(c.NewRecall)} and MRR from {Number(c.OldMrr)} to {Number(c.NewMrr)}.");
        else
            Line("No stable test could be compared.");
        Line();
        Line($"Labels: {string.Join(", ", Counts(evaluation).Where(p => p.Value > 0).Select(p => $"{p.Value} {p.Key.Replace('_', ' ')}"))}.");

        foreach (var (type, title) in problems)
            Findings(title, evaluation.Findings.Where(f => f.Type == type).ToList());

        Labels("Answers whose text changed", waiting.Where(t => !QuoteKept(t)).ToList(), "The quoted text behind these answers is gone, changed or can't be matched. Check them first.");
        Labels("Answers with edits nearby", waiting.Where(QuoteKept).ToList(), "The quoted text is still there, but something else in its section changed. Most of these are usually still right.");

        Findings("New text to review", evaluation.Findings.Where(f => f.Type == FindingType.NewEvidence).ToList());
        Findings("Text found in neither version", evaluation.Findings.Where(f => f.Type == FindingType.UnmatchedText).ToList());

        var notRun = evaluation.Tests.Where(t => t.NotRun is not null).ToList();
        Heading("Tests not run", notRun.Count);
        foreach (var t in notRun.Take(MaxPerList))
            Line($"- `{Inline(t.Test.QueryCaseId)}`: `{Inline(t.NotRun!)}`");
        More(notRun.Count);

        Heading("Changed sections without a test", evaluation.Uncovered.Count);
        foreach (var change in evaluation.Uncovered.Take(MaxPerList))
            Line($"- {change.Kind.ToString().ToLowerInvariant()}: `{Inline((change.New ?? change.Old)!.Location)}`");
        More(evaluation.Uncovered.Count);

        if (evaluation.Limitations.Count > 0)
        {
            Line();
            Line("## Limits of this check");
            Line();
            Line("It checks what the application found, not the answers it writes.");
            Line();
            foreach (var limitation in evaluation.Limitations)
                Line($"- {Sentence(limitation)}.");
        }
        return text.ToString();

        void Line(string line = "") => text.Append(line).Append('\n');

        void Heading(string title, int count, string? explanation = null)
        {
            if (count == 0)
                return;
            Line();
            Line($"## {title} ({count})");
            Line();
            if (explanation is not null)
                Line(explanation);
        }

        void Test(QueryCase test)
        {
            Line();
            Line($"### `{Inline(test.QueryCaseId)}`{(test.Critical ? ", critical" : "")}");
            Line();
            Line($"Question: `{Inline(test.Question)}`");
            Line();
        }

        void Findings(string title, List<Finding> findings)
        {
            Heading(title, findings.Count);
            foreach (var f in findings.Take(MaxPerList))
            {
                Test(evaluation.Tests.First(t => t.Test.QueryCaseId == f.QueryCaseId).Test);
                Line($"{Sentence(f.Explanation)}.{(f.Document is null ? "" : $" Document: `{Inline(f.Document)}`.")}{Rank("Old", f.OldRank)}{Rank("New", f.NewRank)}{(f.Version == DocumentVersion.Old ? " This is the old version." : "")}");
                Code(f.Text);
            }
            More(findings.Count);
        }

        void Labels(string title, List<TestOutcome> tests, string explanation)
        {
            Heading(title, tests.Count, explanation);
            foreach (var t in tests.Take(MaxPerList))
            {
                Test(t.Test);
                Line($"{Sentence(t.Label.Reason)}.{(t.Test.ExpectedAnswer is { } answer ? $" Expected answer: `{Inline(answer)}`" : "")}");
                foreach (var a in t.Label.Anchors.Where(a => a.Class != LabelClass.Stable))
                {
                    Line();
                    Line($"Old text{(a.Old is null ? "" : $", `{Inline(a.Old.Location)}`")}:");
                    Code(a.Anchor.Quote!);
                    if (a.New is not null)
                    {
                        Line();
                        Line($"What is new in that section, `{Inline(a.New.Location)}`:");
                        Code(Added(a.Old, a.New));
                    }
                }
            }
            More(tests.Count);
        }

        void More(int count)
        {
            if (count <= MaxPerList)
                return;
            Line();
            Line($"{count - MaxPerList} more are in `check-result.json`.");
        }

        void Code(string code)
        {
            if (code.Length > MaxText)
                code = code[..MaxText] + "\n…";
            // The fence is longer than any run of backticks inside, so the text can't end it.
            var fence = new string('`', Math.Max(3, LongestRun(code) + 1));
            Line();
            Line(fence + "text");
            Line(code.ReplaceLineEndings("\n"));
            Line(fence);
        }
    }

    /// <summary>The paragraphs of the new section that are not in the old one.</summary>
    static string Added(Section? old, Section @new)
    {
        var added = @new.Text.ReplaceLineEndings("\n").Split("\n\n").Where(p => old is null || !old.Flat.Contains(TextRules.Flatten(p), StringComparison.Ordinal)).ToList();
        return added.Count == 0 ? "(only removals)" : string.Join("\n\n", added);
    }

    static List<TestOutcome> Waiting(Evaluation evaluation) => evaluation.Tests.Where(t => t.Label.Waiting).ToList();

    /// <summary>True if every quote of the test is still in its section, so that only other text there changed.</summary>
    static bool QuoteKept(TestOutcome test) => test.Label.Anchors.All(a => a.QuoteInNew);

    static string Rank(string version, int? rank) => rank is null ? "" : $" {version} rank: {rank}.";

    static int LongestRun(string text)
    {
        int longest = 0, run = 0;
        foreach (var c in text)
            longest = Math.Max(longest, run = c == '`' ? run + 1 : 0);
        return longest;
    }

    // Inside `code`, a backtick would end the code, and | would end a table cell.
    static string Inline(string text) => TextRules.Flatten(text).Replace('`', '\'').Replace("|", "/");

    static string Sentence(string text) => char.ToUpperInvariant(text[0]) + text[1..];

    static string Name<T>(T value) where T : struct, Enum => value.ToString().ToLowerInvariant();

    static string Number(double value) => value.ToString("0.####", CultureInfo.InvariantCulture);
}
