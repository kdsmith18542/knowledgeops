using KnowledgeOps.Core;

namespace KnowledgeOps.UnitTests;

public sealed class LabelTests : IDisposable
{
    readonly Folders folders = new();

    public void Dispose() => folders.Dispose();

    static EvidenceAnchor Anchor(string document, string heading, string quote) => new() { Document = document, HeadingPath = [heading], Quote = quote };

    static QueryCase Case(params EvidenceAnchor[] anchors) => new() { QueryCaseId = "q", Question = "?", ConfirmedBy = "someone", EvidenceAnchors = anchors };

    TestLabel Label(QueryCase test, string old, string @new)
    {
        var (a, b) = (folders.Read("old", ("a.md", old)), folders.Read("new", ("a.md", @new)));
        return Assert.Single(LabelMatcher.Match(new Suite("", [test]), a, b, new Alignment(a, b)));
    }

    const string Old = "# Keep\nkept text\n# Edit\nthe limit is 90\nsecond line\n# Drop\nalpha beta gamma\n";
    const string New = "# Keep\nkept text\n# Edit\nthe limit is 95\nsecond line\n# Fresh\none two three\n";

    [Theory]
    [InlineData("Keep", "kept text", LabelClass.Stable, true)]
    [InlineData("Edit", "the limit is 90", LabelClass.Evolved, false)]
    [InlineData("Drop", "alpha beta", LabelClass.Removed, false)]
    [InlineData("Fresh", "one two", LabelClass.Added, true)]
    [InlineData("Keep", "never written", LabelClass.NeedsReview, false)]
    [InlineData("Wrong", "kept text", LabelClass.NeedsReview, false)]
    public void Each_change_gives_its_class(string heading, string quote, LabelClass expected, bool scored)
    {
        var label = Label(Case(Anchor("a.md", heading, quote)), Old, New);
        Assert.Equal((expected, scored), (label.Class, label.ScoredOnNew));
        Assert.Equal(expected == LabelClass.Stable, label.ScoredOnOld);
    }

    [Fact]
    public void An_edit_elsewhere_in_the_section_says_the_quote_is_still_there()
    {
        var match = Label(Case(Anchor("a.md", "Edit", "second line")), Old, New).Anchors[0];
        Assert.Equal((LabelClass.Evolved, true), (match.Class, match.QuoteInNew));
    }

    [Fact]
    public void Several_anchors_are_stable_only_together()
    {
        var keep = Anchor("a.md", "Keep", "kept text");
        Assert.Equal(LabelClass.Evolved, Label(Case(keep, Anchor("a.md", "Edit", "limit")), Old, New).Class);
        Assert.Equal(LabelClass.Removed, Label(Case(keep, Anchor("a.md", "Edit", "limit"), Anchor("a.md", "Drop", "alpha")), Old, New).Class);
        Assert.Equal(LabelClass.NeedsReview, Label(Case(Anchor("a.md", "Drop", "alpha"), Anchor("a.md", "Drop", "omega")), Old, New).Class);
    }

    [Fact]
    public void A_label_nobody_confirmed_is_never_scored()
    {
        var label = Label(Case(Anchor("a.md", "Keep", "kept text")) with { ConfirmedBy = null }, Old, New);
        Assert.Equal((LabelClass.NeedsReview, false, false), (label.Class, label.ScoredOnOld, label.ScoredOnNew));
    }

    [Fact]
    public void A_label_confirmed_against_the_new_version_is_scored_there_only()
    {
        var digest = folders.Read("digest", ("a.md", New)).Digest;
        var label = Label(Case(Anchor("a.md", "Edit", "the limit is 95")) with { ConfirmedAgainstRevision = digest }, Old, New);
        Assert.Equal((LabelClass.Evolved, false, true), (label.Class, label.ScoredOnOld, label.ScoredOnNew));
    }

    [Fact]
    public void A_label_confirmed_against_some_other_version_needs_review() =>
        Assert.Equal(LabelClass.NeedsReview, Label(Case(Anchor("a.md", "Keep", "kept text")) with { ConfirmedAgainstRevision = "sha256:other" }, Old, New).Class);

    [Fact]
    public void A_document_that_could_not_be_read_is_not_called_removed()
    {
        var a = folders.Read("old", ("a.md", Old));
        var folder = folders.Write("new");
        File.WriteAllBytes(Path.Combine(folder, "a.md"), [0xFF, 0xFE]);
        var b = Revision.Read(folder);
        var label = Assert.Single(LabelMatcher.Match(new Suite("", [Case(Anchor("a.md", "Keep", "kept text"))]), a, b, new Alignment(a, b)));
        Assert.Equal(LabelClass.NeedsReview, label.Class);
        Assert.Contains("not valid UTF-8", label.Reason);
    }

    [Theory]
    [InlineData("{}", "missing")]
    [InlineData("""{"query_case_id":"a","question":"?"}""", "neither")]
    [InlineData("""{"query_case_id":"a","question":"?","evidence_anchors":[{"document":"a.md"}]}""", "needs a quote")]
    [InlineData("not json", ":1:")]
    [InlineData("", "no tests")]
    public void A_bad_suite_is_refused_with_its_line(string line, string message)
    {
        var file = Path.Combine(folders.Write("suite", ("s.jsonl", line)), "s.jsonl");
        Assert.Contains(message, Assert.Throws<InvalidDataException>(() => Suite.Load(file)).Message);
    }

    [Fact]
    public void A_suite_line_is_read()
    {
        const string line = """{"schema_version":"0.2.0","query_case_id":"q1","question":"What?","critical":true,"evidence_anchors":[{"document":"a.md","heading_path":["A"],"quote":"x"}],"confirmed_by":"me"}""";
        var file = Path.Combine(folders.Write("suite", ("s.jsonl", line + "\n\n")), "s.jsonl");
        var test = Assert.Single(Suite.Load(file).Cases);
        Assert.True(test.Critical);
        Assert.Equal(["A"], test.EvidenceAnchors[0].HeadingPath);
    }
}
