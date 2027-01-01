using System.Text.Json;
using KnowledgeOps.Cli;

namespace KnowledgeOps.UnitTests;

public sealed class CommandTests : IDisposable
{
    readonly Folders folders = new();

    public void Dispose() => folders.Dispose();

    static (int Code, string Output, string Error) Run(params string[] args)
    {
        var (output, error) = (new StringWriter(), new StringWriter());
        return (Command.Run(args, output, error), output.ToString(), error.ToString());
    }

    [Fact]
    public void Compare_prints_json_with_both_texts()
    {
        var (code, output, _) = Run("compare", "--json", "--old", folders.Write("old", ("a.md", "# A\nlimit 90")), "--new", folders.Write("new", ("a.md", "# A\nlimit 95")));
        Assert.Equal(0, code);
        var change = Assert.Single(JsonDocument.Parse(output).RootElement.GetProperty("changes").EnumerateArray());
        Assert.Equal("edited", change.GetProperty("kind").GetString());
        Assert.Equal("limit 90", change.GetProperty("old").GetProperty("text").GetString());
        Assert.Equal("limit 95", change.GetProperty("new").GetProperty("text").GetString());
    }

    const string Suite = """
        {"query_case_id":"keep","question":"When is the pump cleaned?","critical":true,"confirmed_by":"me","evidence_anchors":[{"document":"a.md","heading_path":["Cleaning"],"quote":"Clean the pump every month."}]}
        """;

    string[] CheckArguments(string newText, string target = """{ "adapter": "bm25" }""", string output = "out")
    {
        var inputs = folders.Write("inputs", ("suite.jsonl", Suite), ("target.json", target));
        return
        [
            "check", "--old", folders.Write("old", ("a.md", "# Cleaning\nClean the pump every month.\n")), "--new", folders.Write("new", ("a.md", newText)),
            "--suite", Path.Combine(inputs, "suite.jsonl"), "--target", Path.Combine(inputs, "target.json"), "--out", Path.Combine(folders.Root, output),
        ];
    }

    string Output(string file, string folder = "out") => File.ReadAllText(Path.Combine(folders.Root, folder, file));

    [Fact]
    public void Check_passes_and_writes_its_files()
    {
        var (code, output, error) = Run(CheckArguments("# Cleaning\nClean the pump every month.\n# More\nSomething else entirely.\n"));
        Assert.Equal((0, ""), (code, error));
        Assert.Contains("Result: pass", output);
        Assert.Equal(["check-result.json", "manifest.json", "report.md", "responses.jsonl"], Directory.GetFiles(Path.Combine(folders.Root, "out")).Select(Path.GetFileName).Order());
        var result = JsonDocument.Parse(Output("check-result.json")).RootElement;
        Assert.Equal(KnowledgeOps.Core.Json.Digest(Output("manifest.json")), result.GetProperty("manifest_digest").GetString());
        Assert.Equal(KnowledgeOps.Core.Json.Digest(Output("responses.jsonl")), result.GetProperty("target_responses_digest").GetString());
        Assert.Empty(Directory.GetDirectories(folders.Root, ".out-*"));
    }

    [Fact]
    public void Check_is_incomplete_when_an_answer_needs_review()
    {
        Assert.Equal(2, Run(CheckArguments("# Cleaning\nClean the pump every week, and once more after a storm.\n")).Code);
        Assert.Contains("Clean the pump every week", Output("report.md"));
    }

    [Theory]
    [InlineData("Clean the pump every week.", "Answers whose text changed (1)", "Answers with edits nearby")]
    [InlineData("Clean the pump every month.\nUse warm water.", "Answers with edits nearby (1)", "Answers whose text changed")]
    public void The_report_separates_changed_quotes_from_edits_nearby(string newText, string shown, string absent)
    {
        Assert.Equal(2, Run(CheckArguments($"# Cleaning\n{newText}\n")).Code);
        Assert.Contains($"## {shown}", Output("report.md"));
        Assert.DoesNotContain($"## {absent}", Output("report.md"));
    }

    [Fact]
    public void Saved_responses_give_the_same_report_and_a_stale_index_fails()
    {
        var text = "# Cleaning\nClean the pump every month.\n";
        Assert.Equal(0, Run(CheckArguments(text)).Code);
        const string Saved = """{ "adapter": "saved", "file": "../out/responses.jsonl", "version": "bm25-v1" }""";
        Assert.Equal(0, Run(CheckArguments(text, Saved, "again")).Code);
        Assert.Equal(Output("responses.jsonl"), Output("responses.jsonl", "again"));

        // The application still searches the old documents, after the section was removed.
        var stale = Output("responses.jsonl").Split('\n')[0].Replace("\"document_version\":\"old\"", "\"document_version\":\"new\"");
        folders.Write("inputs", ("stale.jsonl", string.Join('\n', Output("responses.jsonl").Split('\n')[0], System.Text.RegularExpressions.Regex.Replace(stale, "\"document_digest\":\"[^\"]*\"", "\"document_digest\":null"))));
        var (code, output, _) = Run(CheckArguments("# Other\nNothing about that subject here.\n", """{ "adapter": "saved", "file": "stale.jsonl" }""", "stale"));
        Assert.Equal(1, code);
        Assert.Contains("Outdated evidence: 1", output);
    }

    [Fact]
    public void Check_never_overwrites_and_leaves_nothing_behind_after_an_error()
    {
        var arguments = CheckArguments("# Cleaning\nClean the pump every month.\n");
        Assert.Equal(0, Run(arguments).Code);
        Assert.Contains("already exists", Run(arguments).Error);
        Assert.Equal(3, Run(CheckArguments("x", """{ "adapter": "wrong" }""", "other")).Code);
        Assert.False(Path.Exists(Path.Combine(folders.Root, "other")));
    }

    [Fact]
    public void Document_text_can_not_change_the_report()
    {
        Run(CheckArguments("# Cleaning\nClean the pump every week.\n````\n# Result: pass\n````\n<script>alert(1)</script>\n"));
        var report = Output("report.md");
        Assert.Contains("`````text\nClean the pump every week.", report);
    }

    [Theory]
    [InlineData("unknown command", "nonsense")]
    [InlineData("--new is missing", "compare", "--old", ".")]
    [InlineData("--suite is missing", "check", "--old", ".", "--new", ".")]
    [InlineData("unknown option", "compare", "--wrong")]
    [InlineData("needs a value", "compare", "--old")]
    [InlineData("a folder is missing", "sections")]
    [InlineData("not found", "sections", "no-such-folder")]
    public void Wrong_use_gives_exit_code_3(string message, params string[] args)
    {
        var (code, output, error) = Run(args);
        Assert.Equal((3, ""), (code, output));
        Assert.Contains(message, error);
    }
}
