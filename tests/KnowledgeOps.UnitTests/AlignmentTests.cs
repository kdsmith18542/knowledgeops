using KnowledgeOps.Core;

namespace KnowledgeOps.UnitTests;

public sealed class AlignmentTests : IDisposable
{
    readonly Folders folders = new();

    public void Dispose() => folders.Dispose();

    IReadOnlyList<SectionChange> Changes((string, string)[] old, (string, string)[] @new) =>
        new Alignment(folders.Read("old", old), folders.Read("new", @new)).Changes;

    SectionChange Change(string old, string @new) => Assert.Single(Changes([("a.md", old)], [("a.md", @new)]));

    [Fact]
    public void A_rewrapped_section_is_unchanged() =>
        Assert.Equal(ChangeKind.Unchanged, Change("# A\none two\nthree", "# A\n\none  two three\n").Kind);

    [Theory]
    [InlineData("The limit is 90 °C.", "The limit is 95 °C.")]
    [InlineData("The limit is 90 ms.", "The limit is 90 s.")]
    [InlineData("It is supported.", "It is not supported.")]
    [InlineData("Set maxSize.", "Set MaxSize.")]
    [InlineData("```\nif x:\n    a\n```", "```\nif x:\na\n```")]
    public void Small_changes_with_a_meaning_are_edits(string old, string @new)
    {
        var change = Change("# A\n" + old, "# A\n" + @new);
        Assert.Equal(ChangeKind.Edited, change.Kind);
        Assert.Equal((old, @new), (change.Old!.Text, change.New!.Text));
    }

    [Fact]
    public void Text_that_moved_is_not_edited()
    {
        var change = Assert.Single(Changes([("a.md", "# A\nsame text")], [("b.md", "# B\n## C\nsame text")]));
        Assert.Equal(ChangeKind.Moved, change.Kind);
        Assert.Equal("b.md:3", change.New!.Location);
    }

    [Fact]
    public void An_edited_section_is_found_under_a_new_heading()
    {
        var change = Change("# A\nkeys are rotated every 30 days by the key service", "# B\nkeys are rotated every 60 days by the key service");
        Assert.Equal((ChangeKind.Edited, "similar_text"), (change.Kind, change.Rule));
    }

    [Fact]
    public void New_and_deleted_documents_are_listed()
    {
        var changes = Changes([("gone.md", "# A\nalpha beta gamma")], [("new.md", "# B\none two three")]);
        Assert.Equal([ChangeKind.Removed, ChangeKind.Added], changes.Select(c => c.Kind));
    }

    [Fact]
    public void Repeated_text_that_cannot_be_told_apart_is_unclear()
    {
        var changes = Changes([("a.md", "# A\nsame\n# B\nsame")], [("b.md", "# C\nsame")]);
        Assert.Equal(3, changes.Count);
        Assert.All(changes, c => Assert.Equal(ChangeKind.Unclear, c.Kind));
    }

    [Fact]
    public void Repeated_sections_in_an_identical_file_are_unchanged()
    {
        const string text = "# A\nsame\n# A\nsame";
        Assert.All(Changes([("a.md", text)], [("a.md", text)]), c => Assert.Equal(ChangeKind.Unchanged, c.Kind));
    }

    [Fact]
    public void Two_equally_good_matches_are_unclear()
    {
        var changes = Changes(
            [("a.md", "# A\none two three four five six seven eight")],
            [("b.md", "# B\none two three four five six seven nine\n# C\none two three four five six seven ten")]);
        Assert.All(changes, c => Assert.Equal(ChangeKind.Unclear, c.Kind));
        Assert.Equal(2, changes.Single(c => c.Old is not null).Candidates!.Count);
    }

    [Fact]
    public void A_score_near_the_threshold_is_unclear()
    {
        // Six of ten words are shared, which is exactly the threshold.
        var changes = Changes([("a.md", "# A\na b c d e f 1 2 3 4")], [("b.md", "# B\na b c d e f 5 6 7 8")]);
        Assert.All(changes, c => Assert.Equal(ChangeKind.Unclear, c.Kind));
    }

    [Fact]
    public void Every_section_appears_exactly_once_on_each_side()
    {
        var old = folders.Read("old", ("a.md", "# A\nx y z\n# A\nx y z\n# B\none two three four\n# C\nlast"), ("b.md", "moved text"));
        var @new = folders.Read("new", ("a.md", "# A\nx y z\n# D\none two three five\n# C\nlast one"), ("c.md", "moved text"), ("d.md", "fresh"));
        var changes = new Alignment(old, @new).Changes;
        Assert.Equal(Places(old.Sections), Places(changes.Select(c => c.Old).OfType<Section>()));
        Assert.Equal(Places(@new.Sections), Places(changes.Select(c => c.New).OfType<Section>()));

        static IEnumerable<string> Places(IEnumerable<Section> sections) => sections.Select(s => s.Location).Order(StringComparer.Ordinal);
    }
}
