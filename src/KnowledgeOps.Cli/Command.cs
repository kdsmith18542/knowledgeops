using System.Text.Json;
using KnowledgeOps.Core;

namespace KnowledgeOps.Cli;

public static class Command
{
    const string Help = """
        knowledgeops: check a document update before it reaches your RAG application.

          knowledgeops check --old DIR --new DIR --suite FILE --target FILE --out DIR
                                                              run the tests on both versions and write a report
          knowledgeops compare --old DIR --new DIR [--json]   show which sections changed
          knowledgeops sections DIR [--json]                  list the sections of a document folder
          knowledgeops --version

        Exit codes: 0 done or passed, 1 the check failed, 2 the check is incomplete,
        3 the command could not finish.
        """;

    public static int Run(string[] args, TextWriter output, TextWriter error)
    {
        try
        {
            switch (args)
            {
                case [] or ["--help" or "-h" or "help", ..]:
                    output.WriteLine(Help);
                    return 0;
                case ["--version"]:
                    output.WriteLine(Check.SoftwareVersion);
                    return 0;
                case ["check", .. var rest]:
                    var options = new Options(rest, ["old", "new", "suite", "target", "out"], []);
                    return (int)Check.Run(options.Required("old"), options.Required("new"), options.Required("suite"), options.Required("target"), options.Required("out"), output).GetAwaiter().GetResult();
                case ["compare", .. var rest]:
                    Compare(new Options(rest, ["old", "new"], ["json"]), output);
                    return 0;
                case ["sections", .. var rest]:
                    Sections(new Options(rest, [], ["json"], positional: 1), output);
                    return 0;
                default:
                    throw new UsageException($"unknown command: {args[0]}");
            }
        }
        catch (UsageException e)
        {
            error.WriteLine($"knowledgeops: {e.Message}. Run knowledgeops --help.");
            return 3;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or InvalidDataException)
        {
            error.WriteLine($"knowledgeops: {e.Message}");
            return 3;
        }
    }

    static void Compare(Options options, TextWriter output)
    {
        var oldRevision = Revision.Read(options.Required("old"));
        var newRevision = Revision.Read(options.Required("new"));
        var changes = new Alignment(oldRevision, newRevision).Changes;
        if (options.Has("json"))
        {
            Write(output, new
            {
                Json.SchemaVersion,
                OldDigest = oldRevision.Digest,
                NewDigest = newRevision.Digest,
                Rules = new { Reader = Revision.ReaderVersion, SectionAlignment = Alignment.Version },
                Changes = changes.Select(c => new { c.Kind, c.Rule, c.Similarity, Old = View(c.Old), New = View(c.New), Candidates = c.Candidates?.Select(View) }),
                NotRead = new { Old = NotRead(oldRevision), New = NotRead(newRevision) },
            });
            return;
        }
        foreach (var kind in Enum.GetValues<ChangeKind>())
            output.WriteLine($"{kind.ToString().ToLowerInvariant(),-10}{changes.Count(c => c.Kind == kind),6}");
        foreach (var c in changes.Where(c => c.Kind != ChangeKind.Unchanged))
        {
            output.WriteLine();
            output.WriteLine($"{c.Kind.ToString().ToLowerInvariant()}: {c.Old?.Location ?? "-"} -> {c.New?.Location ?? "-"}  {(c.New ?? c.Old)!.Heading}");
        }
        foreach (var (name, revision) in new[] { ("old", oldRevision), ("new", newRevision) })
            foreach (var d in revision.Documents.Where(d => d.Status != ReadStatus.Read))
                output.WriteLine($"not read ({name}): {d.Path}: {d.Reason}");
    }

    static void Sections(Options options, TextWriter output)
    {
        var revision = Revision.Read(options.Positional[0]);
        if (options.Has("json"))
            Write(output, new { Json.SchemaVersion, revision.Digest, Sections = revision.Sections.Select(View), NotRead = NotRead(revision) });
        else
            foreach (var s in revision.Sections)
                output.WriteLine($"{s.Location}  {s.Heading}");
    }

    static object? View(Section? s) => s is null ? null : new { s.Document, s.HeadingPath, s.StartLine, s.EndLine, s.Text };

    static object NotRead(Revision revision) => revision.Documents.Where(d => d.Status != ReadStatus.Read).Select(d => new { d.Path, d.Status, d.Reason });

    static void Write(TextWriter output, object value) => output.WriteLine(JsonSerializer.Serialize(value, Json.Indented));
}

public sealed class UsageException(string message) : Exception(message);

/// <summary>Options written as --name VALUE, and switches written as --name.</summary>
public sealed class Options
{
    readonly Dictionary<string, string> values = [];

    public IReadOnlyList<string> Positional { get; }

    public Options(string[] args, string[] names, string[] switches, int positional = 0)
    {
        var rest = new List<string>();
        for (var i = 0; i < args.Length; i++)
        {
            if (!args[i].StartsWith("--", StringComparison.Ordinal))
            {
                rest.Add(args[i]);
                continue;
            }
            var name = args[i][2..];
            if (!names.Contains(name) && !switches.Contains(name))
                throw new UsageException($"unknown option: {args[i]}");
            if (names.Contains(name) && i + 1 == args.Length)
                throw new UsageException($"{args[i]} needs a value");
            if (!values.TryAdd(name, names.Contains(name) ? args[++i] : ""))
                throw new UsageException($"--{name} is given twice");
        }
        if (rest.Count != positional)
            throw new UsageException(rest.Count > positional ? $"unexpected argument: {rest[positional]}" : "a folder is missing");
        Positional = rest;
    }

    public bool Has(string name) => values.ContainsKey(name);

    public string? Value(string name) => values.GetValueOrDefault(name);

    public string Required(string name) => values.GetValueOrDefault(name) ?? throw new UsageException($"--{name} is missing");
}
