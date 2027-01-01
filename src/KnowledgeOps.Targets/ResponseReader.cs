using System.Diagnostics;
using System.Text.Json;
using System.Text.RegularExpressions;
using KnowledgeOps.Core;

namespace KnowledgeOps.Targets;

/// <summary>A question that could not be answered. The message goes into the response.</summary>
sealed class TargetException(string message) : Exception(message);

/// <summary>Reads the application's JSON. It is untrusted: anything unexpected makes the response fail.</summary>
static class ResponseReader
{
    public static Regex Pattern(string pattern)
    {
        try
        {
            return new Regex(pattern, RegexOptions.CultureInvariant, TimeSpan.FromSeconds(1));
        }
        catch (ArgumentException e)
        {
            throw new InvalidDataException($"document_pattern: {e.Message}");
        }
    }

    public static IReadOnlyList<RetrievedText> Read(ReadOnlyMemory<byte> json, ResponseMapping mapping)
    {
        try
        {
            using var document = JsonDocument.Parse(json);
            if (Find(document.RootElement, mapping.Results) is not { ValueKind: JsonValueKind.Array } list)
                throw new TargetException(mapping.Results.Length == 0 ? "the response is not a list" : $"the response has no list named {mapping.Results}");
            var pattern = mapping.DocumentPattern is { } p ? Pattern(p) : null;
            var results = new List<RetrievedText>();
            foreach (var item in list.EnumerateArray())
            {
                if (Find(item, mapping.Text) is not { ValueKind: JsonValueKind.String } text)
                    throw new TargetException($"result {results.Count + 1} has no text named {mapping.Text}");
                var name = mapping.Document is { } path && Find(item, path) is { ValueKind: JsonValueKind.String } d ? d.GetString() : null;
                if (name is not null && pattern is not null)
                    name = pattern.Match(name) is { Success: true, Groups.Count: > 1 } match ? match.Groups[1].Value : null;
                var score = mapping.Score is { } s && Find(item, s) is { ValueKind: JsonValueKind.Number } n ? n.GetDouble() : default(double?);
                results.Add(new(results.Count + 1, text.GetString()!, Clean(name), score));
            }
            return results;
        }
        // InvalidOperationException: a string with half of a surrogate pair can't be read as text.
        catch (Exception e) when (e is JsonException or InvalidOperationException)
        {
            throw new TargetException("the response is not valid JSON");
        }
        catch (RegexMatchTimeoutException)
        {
            throw new TargetException("document_pattern took too long");
        }
    }

    static string? Clean(string? name)
    {
        name = name?.Replace('\\', '/');
        while (name?.StartsWith("./", StringComparison.Ordinal) == true)
            name = name[2..];
        return string.IsNullOrWhiteSpace(name) ? null : name;
    }

    static JsonElement? Find(JsonElement element, string path)
    {
        if (path.Length == 0)
            return element;
        foreach (var name in path.Split('.'))
            if (element.ValueKind != JsonValueKind.Object || !element.TryGetProperty(name, out element))
                return null;
        return element;
    }

    /// <summary>Asks one question and turns every expected failure into a failed response.</summary>
    public static async Task<TargetResponse> Ask(QueryCase test, DocumentVersion version, Func<Task<IReadOnlyList<RetrievedText>>> ask, CancellationToken cancel)
    {
        var watch = Stopwatch.StartNew();
        var response = new TargetResponse { QueryCaseId = test.QueryCaseId, Question = test.Question, Persona = test.Persona, DocumentVersion = version, Status = ResponseStatus.Ok };
        try
        {
            var results = await ask();
            return response with { Results = results, ElapsedMs = watch.ElapsedMilliseconds, Missing = results.Any(r => r.Document is null) ? ["document"] : [] };
        }
        catch (TargetException e)
        {
            return response with { Status = ResponseStatus.Failed, Error = e.Message, ElapsedMs = watch.ElapsedMilliseconds };
        }
        catch (OperationCanceledException) when (!cancel.IsCancellationRequested)
        {
            return response with { Status = ResponseStatus.Failed, Error = "the application took too long", ElapsedMs = watch.ElapsedMilliseconds };
        }
    }

    /// <summary>Reads a stream to its end, or fails once it is larger than allowed.</summary>
    public static async Task<ReadOnlyMemory<byte>> ReadLimited(Stream stream, int limit, CancellationToken cancel)
    {
        var buffer = new MemoryStream();
        var chunk = new byte[16 * 1024];
        int count;
        while ((count = await stream.ReadAsync(chunk, cancel)) > 0)
        {
            if (buffer.Length + count > limit)
                throw new TargetException($"the response is larger than {limit} bytes");
            buffer.Write(chunk, 0, count);
        }
        return buffer.GetBuffer().AsMemory(0, (int)buffer.Length);
    }
}
