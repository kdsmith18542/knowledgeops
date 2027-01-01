using System.Text.Json;
using System.Text.Json.Serialization;
using System.Text.RegularExpressions;
using KnowledgeOps.Core;

namespace KnowledgeOps.Targets;

public enum AdapterKind
{
    Command,
    Http,
    Saved,
    Bm25,
}

/// <summary>Where to find the results in the application's JSON. Names are separated by dots: record.title.</summary>
public sealed record ResponseMapping
{
    /// <summary>The list of results. Empty if the whole response is the list.</summary>
    public string Results { get; init; } = "";

    public string Text { get; init; } = "text";

    public string? Document { get; init; }

    /// <summary>A regular expression whose first group is the document path, for applications that add more to the name.</summary>
    public string? DocumentPattern { get; init; }

    public string? Score { get; init; }
}

/// <summary>The target file: which application to ask, and how.</summary>
[JsonUnmappedMemberHandling(JsonUnmappedMemberHandling.Disallow)]
public sealed partial record TargetSettings
{
    public required AdapterKind Adapter { get; init; }

    /// <summary>The application's own version, copied into the release record.</summary>
    public string? Version { get; init; }

    public int Limit { get; init; } = 5;

    public int TimeoutSeconds { get; init; } = 30;

    public int MaxResponseBytes { get; init; } = 4 * 1024 * 1024;

    /// <summary>The program and its arguments. It is started directly, without a shell.</summary>
    public IReadOnlyList<string> Command { get; init; } = [];

    public string? Url { get; init; }

    public string Method { get; init; } = "POST";

    public JsonElement? Body { get; init; }

    /// <summary>Header names and the environment variables that hold their values, so that no secret is in this file.</summary>
    public IReadOnlyDictionary<string, string> HeadersFromEnvironment { get; init; } = new Dictionary<string, string>();

    /// <summary>The file with saved responses, relative to the target file.</summary>
    public string? File { get; init; }

    /// <summary>Values for your own placeholders, such as the index to search, for each version of the documents.</summary>
    public IReadOnlyDictionary<string, string> Old { get; init; } = new Dictionary<string, string>();

    public IReadOnlyDictionary<string, string> New { get; init; } = new Dictionary<string, string>();

    public ResponseMapping Response { get; init; } = new();

    static readonly JsonSerializerOptions options = new(Json.Lines) { ReadCommentHandling = JsonCommentHandling.Skip, AllowTrailingCommas = true };

    static readonly string[] builtIn = ["question", "persona", "version", "limit"];

    public static ITarget Open(string file, Revision oldRevision, Revision newRevision)
    {
        var bytes = System.IO.File.ReadAllBytes(file);
        TargetSettings settings;
        try
        {
            settings = JsonSerializer.Deserialize<TargetSettings>(bytes, options) ?? throw new JsonException("the file is null");
        }
        catch (JsonException e)
        {
            throw new InvalidDataException($"{file}: {e.Message}");
        }
        var digest = Json.Digest(bytes);
        Require(settings.Limit is > 0 and <= 1000, "limit must be between 1 and 1000");
        Require(settings.TimeoutSeconds is > 0 and <= 3600, "timeout_seconds must be between 1 and 3600");
        Require(settings.MaxResponseBytes > 0, "max_response_bytes must be more than 0");
        Require(settings.Old.Keys.Order().SequenceEqual(settings.New.Keys.Order()), "old and new must define the same names");
        Require(!settings.Old.Keys.Intersect(builtIn).Any(), $"old and new can't redefine {string.Join(", ", builtIn)}");
        switch (settings.Adapter)
        {
            case AdapterKind.Command:
                Require(settings.Command.Count > 0 && settings.Command[0].Length > 0, "command is missing");
                CheckPlaceholders(settings.Command);
                return new CommandTarget(settings, digest);
            case AdapterKind.Http:
                Require(settings.Url is not null, "url is missing");
                CheckPlaceholders([settings.Url!, settings.Body?.GetRawText() ?? ""]);
                return new HttpTarget(settings, digest);
            case AdapterKind.Saved:
                Require(settings.File is not null, "file is missing");
                return new SavedTarget(settings, Path.Combine(Path.GetDirectoryName(Path.GetFullPath(file))!, settings.File!), oldRevision, newRevision);
            default:
                return new Bm25Target(settings, digest, oldRevision, newRevision);
        }

        void CheckPlaceholders(IReadOnlyList<string> templates)
        {
            var used = templates.SelectMany(t => Placeholder().Matches(t)).Select(m => m.Groups[1].Value).ToHashSet();
            Require(used.Contains("question"), "nothing uses {question}");
            foreach (var name in used)
                Require(builtIn.Contains(name) || settings.Old.ContainsKey(name), $"{{{name}}} is not defined in old and new");
            // The same address for both versions would compare the live application with itself.
            Require(used.Contains("version") || used.Any(settings.Old.ContainsKey), "both versions would ask the same index; use {version} or a value from old and new");
            _ = settings.Response.DocumentPattern is { } pattern ? ResponseReader.Pattern(pattern) : null;
        }

        void Require(bool condition, string message)
        {
            if (!condition)
                throw new InvalidDataException($"{file}: {message}");
        }
    }

    public bool Uses(string name, params IEnumerable<string> templates) => templates.Any(t => t.Contains($"{{{name}}}", StringComparison.Ordinal));

    /// <summary>Fills in {name} once. A value that contains a placeholder itself is left as it is.</summary>
    public string Fill(string template, QueryCase test, DocumentVersion version, Func<string, string>? escape = null) =>
        Placeholder().Replace(template, m => (escape ?? (v => v))(m.Groups[1].Value switch
        {
            "question" => test.Question,
            "persona" => test.Persona ?? "",
            "version" => version == DocumentVersion.Old ? "old" : "new",
            "limit" => Limit.ToString(),
            var name => (version == DocumentVersion.Old ? Old : New).GetValueOrDefault(name, m.Value),
        }));

    [GeneratedRegex(@"\{([a-z][a-z0-9_]*)\}")]
    private static partial Regex Placeholder();
}
