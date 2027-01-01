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

    [Theory]
    [InlineData("unknown command", "nonsense")]
    [InlineData("--new is missing", "compare", "--old", ".")]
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
