using System.Text.Json;
using KnowledgeOps.Core;

namespace KnowledgeOps.Targets;

/// <summary>Replays the responses.jsonl of an earlier check, or a file written by another tool.</summary>
sealed class SavedTarget : ITarget
{
    readonly TargetSettings settings;

    readonly Dictionary<(string, DocumentVersion), TargetResponse> saved = [];

    readonly Dictionary<DocumentVersion, string> digests;

    public SavedTarget(TargetSettings settings, string file, Revision oldRevision, Revision newRevision)
    {
        this.settings = settings;
        digests = new() { [DocumentVersion.Old] = oldRevision.Digest, [DocumentVersion.New] = newRevision.Digest };
        ConfigurationDigest = Json.Digest(File.ReadAllBytes(file));
        var number = 0;
        foreach (var line in File.ReadLines(file))
        {
            number++;
            if (string.IsNullOrWhiteSpace(line))
                continue;
            try
            {
                var response = JsonSerializer.Deserialize<TargetResponse>(line, Json.Lines) ?? throw new JsonException("the line is null");
                if (!saved.TryAdd((response.QueryCaseId, response.DocumentVersion), response))
                    throw new JsonException("this test and version are saved twice");
            }
            catch (JsonException e)
            {
                throw new InvalidDataException($"{file}:{number}: {e.Message}");
            }
        }
    }

    public string Adapter => "saved";

    public string? Version => settings.Version;

    public string ConfigurationDigest { get; }

    public int Limit => settings.Limit;

    public bool SupportsPersona => true;

    public Task<TargetResponse> Ask(QueryCase test, DocumentVersion version, CancellationToken cancel)
    {
        var error = !saved.TryGetValue((test.QueryCaseId, version), out var response) ? "no response was saved"
            : response.Question != test.Question || response.Persona != test.Persona ? "the saved response is for another question or persona"
            : response.DocumentDigest is { } digest && digest != digests[version] ? "the saved response is for other documents"
            : null;
        return Task.FromResult(error is null ? response! : new TargetResponse
        {
            QueryCaseId = test.QueryCaseId,
            Question = test.Question,
            Persona = test.Persona,
            DocumentVersion = version,
            Status = ResponseStatus.Failed,
            Error = error,
        });
    }
}
