using KnowledgeOps.Core;

namespace KnowledgeOps.UnitTests;

public sealed class RevisionTests : IDisposable
{
    readonly Folders folders = new();

    public void Dispose() => folders.Dispose();

    [Fact]
    public void Reading_twice_gives_the_same_digest_and_sections()
    {
        var folder = folders.Write("docs", ("b.md", "# B\n\ntext"), ("a/a.md", "# A\n\nother"));
        var first = Revision.Read(folder);
        var second = Revision.Read(folder);

        Assert.Equal(first.Digest, second.Digest);
        Assert.Equal(["a/a.md", "b.md"], first.Documents.Select(d => d.Path));
        Assert.Equal(first.Sections.Select(s => (s.Location, s.Text)), second.Sections.Select(s => (s.Location, s.Text)));
    }

    [Fact]
    public void Any_changed_byte_or_path_changes_the_digest()
    {
        var digest = folders.Read("one", ("a.md", "text")).Digest;
        Assert.NotEqual(digest, folders.Read("two", ("a.md", "text ")).Digest);
        Assert.NotEqual(digest, folders.Read("three", ("b.md", "text")).Digest);
        Assert.NotEqual(digest, folders.Read("four", ("a.md", "text"), ("c.pdf", "x")).Digest);
    }

    [Fact]
    public void Every_file_that_is_not_read_has_a_reason()
    {
        var folder = folders.Write("docs", ("a.md", "text"), ("b.pdf", "x"), ("nul.txt", "a\0b"), ("big.md", new string('x', 200)), (".git/config", "x"));
        File.WriteAllBytes(Path.Combine(folder, "latin.md"), [0x63, 0x61, 0x66, 0xE9]);
        var revision = Revision.Read(folder, maxFileBytes: 100);

        Assert.Equal(
            [
                ("a.md", ReadStatus.Read, null),
                ("b.pdf", ReadStatus.Skipped, "unsupported file type"),
                ("big.md", ReadStatus.Skipped, "larger than 100 bytes"),
                ("latin.md", ReadStatus.Failed, "not valid UTF-8"),
                ("nul.txt", ReadStatus.Failed, "contains a NUL character"),
            ],
            revision.Documents.Select(d => (d.Path, d.Status, d.Reason)));
    }

    [Fact]
    public void Links_are_not_followed_out_of_the_folder()
    {
        var outside = folders.Write("outside", ("secret.md", "secret"));
        var folder = folders.Write("docs", ("a.md", "text"));
        try
        {
            File.CreateSymbolicLink(Path.Combine(folder, "file.md"), Path.Combine(outside, "secret.md"));
            Directory.CreateSymbolicLink(Path.Combine(folder, "folder"), outside);
        }
        catch (IOException) when (OperatingSystem.IsWindows())
        {
            Assert.Skip("Creating links needs a permission this Windows account doesn't have.");
        }

        var revision = Revision.Read(folder);
        Assert.Equal(["a.md"], revision.Sections.Select(s => s.Document));
        Assert.Equal(2, revision.Documents.Count(d => d.Reason == "link"));
    }

    [Fact]
    public void Sections_have_heading_paths_and_lines()
    {
        var sections = folders.Read("docs", ("a.md", """
            intro

            # One
            first

            ## Two ##
            second
            more

            ```sh
            # not a heading
            ```

            Three
            =====
            third
            ## Empty
            ## Four
            - item
            ---
            after the rule
            """)).Sections;

        Assert.Equal(
            [
                ("", 1, 1),
                ("One", 4, 4),
                ("One/Two", 7, 12),
                ("Three", 16, 16),
                ("Three/Four", 19, 21),
            ],
            sections.Select(s => (string.Join('/', s.HeadingPath), s.StartLine, s.EndLine)));
        var lines = File.ReadAllLines(Path.Combine(folders.Root, "docs", "a.md"));
        Assert.All(sections, s => Assert.Equal(string.Join('\n', lines[(s.StartLine - 1)..s.EndLine]), s.Text));
    }

    [Fact]
    public void Line_endings_do_not_change_the_sections()
    {
        const string text = "# A\n\none\ntwo\n\n```\ncode\n```\n";
        var unix = folders.Read("unix", ("a.md", text)).Sections;
        var windows = folders.Read("windows", ("a.md", "\uFEFF" + text.Replace("\n", "\r\n"))).Sections;
        Assert.Equal(unix.Select(s => (s.Location, s.Normalized)), windows.Select(s => (s.Location, s.Normalized)));
    }
}
