using System.Text.Json;
using System.Text.Json.Serialization;

namespace KnowledgeOps.Core;

/// <summary>Where a test expects its evidence. It names text, never a chunk, so it can be matched to every version.</summary>
public sealed record EvidenceAnchor
{
    public required string Document { get; init; }

    public IReadOnlyList<string> HeadingPath { get; init; } = [];

    /// <summary>Text from that section. A forbidden anchor may leave it out to cover the whole document.</summary>
    public string? Quote { get; init; }
}

public sealed record QueryCase
{
    public required string QueryCaseId { get; init; }

    public required string Question { get; init; }

    public string QueryClass { get; init; } = "general";

    public bool Critical { get; init; }

    public string? Persona { get; init; }

    public IReadOnlyList<EvidenceAnchor> EvidenceAnchors { get; init; } = [];

    /// <summary>Text this persona must never receive. A test that has any is a permission test.</summary>
    public IReadOnlyList<EvidenceAnchor> Forbidden { get; init; } = [];

    public string? ExpectedAnswer { get; init; }

    /// <summary>Who confirmed the label. A test without a name here is never scored.</summary>
    public string? ConfirmedBy { get; init; }

    /// <summary>The digest of the version the label was confirmed against. Without one, it is the old version.</summary>
    public string? ConfirmedAgainstRevision { get; init; }

    [JsonExtensionData]
    public IDictionary<string, JsonElement>? Other { get; init; }
}

public sealed record Suite(string Digest, IReadOnlyList<QueryCase> Cases)
{
    /// <summary>Reads a suite with one test per line.</summary>
    public static Suite Load(string file)
    {
        var bytes = File.ReadAllBytes(file);
        var cases = new List<QueryCase>();
        var ids = new HashSet<string>(StringComparer.Ordinal);
        var number = 0;
        foreach (var line in File.ReadLines(file))
        {
            number++;
            if (string.IsNullOrWhiteSpace(line))
                continue;
            QueryCase test;
            try
            {
                test = JsonSerializer.Deserialize<QueryCase>(line, Json.Lines) ?? throw new JsonException("the line is null");
            }
            catch (JsonException e)
            {
                throw new InvalidDataException($"{file}:{number}: {e.Message}");
            }
            Require(!string.IsNullOrWhiteSpace(test.QueryCaseId) && ids.Add(test.QueryCaseId), "query_case_id is empty or used twice");
            Require(!string.IsNullOrWhiteSpace(test.Question), "question is empty");
            Require(test.EvidenceAnchors.Count + test.Forbidden.Count > 0, "the test has neither evidence_anchors nor forbidden");
            Require(test.EvidenceAnchors.All(a => !string.IsNullOrWhiteSpace(a.Quote)), "every evidence anchor needs a quote");
            cases.Add(test);
        }
        if (cases.Count == 0)
            throw new InvalidDataException($"{file}: the suite has no tests");
        return new Suite(Json.Digest(bytes), cases);

        void Require(bool condition, string message)
        {
            if (!condition)
                throw new InvalidDataException($"{file}:{number}: {message}");
        }
    }
}
