using System.Text.Json.Serialization;

namespace KnowledgeOps.Core;

public enum DocumentVersion
{
    Old,
    New,
}

public enum ResponseStatus
{
    Ok,
    Failed,
}

/// <summary>One piece of text the application returned. <see cref="Document"/> is null when the application did not say where it is from.</summary>
public sealed record RetrievedText(int Rank, string Text, string? Document = null, double? Score = null);

/// <summary>What the application returned for one question, persona and document version. Saved as one line of responses.jsonl.</summary>
public sealed record TargetResponse
{
    public string SchemaVersion { get; init; } = Json.SchemaVersion;

    public required string QueryCaseId { get; init; }

    public required string Question { get; init; }

    public string? Persona { get; init; }

    public required DocumentVersion DocumentVersion { get; init; }

    /// <summary>The digest of the documents the question was asked about.</summary>
    public string? DocumentDigest { get; init; }

    public required ResponseStatus Status { get; init; }

    public string? Error { get; init; }

    public IReadOnlyList<RetrievedText> Results { get; init; } = [];

    public long ElapsedMs { get; init; }

    /// <summary>Information the application did not give.</summary>
    public IReadOnlyList<string> Missing { get; init; } = [];

    [JsonIgnore]
    public bool Ok => Status == ResponseStatus.Ok;
}

/// <summary>The application being checked. It never throws for a failed question; the response says what went wrong.</summary>
public interface ITarget
{
    string Adapter { get; }

    /// <summary>The application's own version, as its settings give it.</summary>
    string? Version { get; }

    /// <summary>A digest of the settings that decide what is returned.</summary>
    string ConfigurationDigest { get; }

    /// <summary>How many results are asked for. Recall is measured within this many.</summary>
    int Limit { get; }

    /// <summary>False if a persona can't be passed on. A permission test then can't run.</summary>
    bool SupportsPersona { get; }

    Task<TargetResponse> Ask(QueryCase test, DocumentVersion version, CancellationToken cancel);
}
