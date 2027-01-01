using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using KnowledgeOps.Core;

namespace KnowledgeOps.Targets;

/// <summary>Sends one request for each question and reads JSON from the reply.</summary>
sealed class HttpTarget : ITarget
{
    readonly TargetSettings settings;

    readonly HttpClient client;

    readonly Dictionary<string, string> headers = [];

    public HttpTarget(TargetSettings settings, string digest)
    {
        this.settings = settings;
        ConfigurationDigest = digest;
        // A redirect could send the question and the headers to another server.
        client = new(new SocketsHttpHandler { AllowAutoRedirect = false }) { Timeout = Timeout.InfiniteTimeSpan };
        foreach (var (name, variable) in settings.HeadersFromEnvironment)
            headers[name] = Environment.GetEnvironmentVariable(variable) ?? throw new InvalidDataException($"the environment variable {variable} is not set");
        foreach (var version in Enum.GetValues<DocumentVersion>())
            if (!Uri.TryCreate(Address(new() { QueryCaseId = "", Question = "q" }, version), UriKind.Absolute, out var uri) || uri.Scheme is not ("http" or "https"))
                throw new InvalidDataException("url must start with http:// or https://");
    }

    public string Adapter => "http";

    public string? Version => settings.Version;

    public string ConfigurationDigest { get; }

    public int Limit => settings.Limit;

    public bool SupportsPersona => settings.Uses("persona", settings.Url!, settings.Body?.GetRawText() ?? "");

    public Task<TargetResponse> Ask(QueryCase test, DocumentVersion version, CancellationToken cancel) =>
        ResponseReader.Ask(test, version, () => Send(test, version, cancel), cancel);

    // Values from old and new may be a whole address; the question and persona are always escaped.
    string Address(QueryCase test, DocumentVersion version) =>
        settings.Fill(settings.Url!, test with { Question = Uri.EscapeDataString(test.Question), Persona = test.Persona is { } p ? Uri.EscapeDataString(p) : null }, version);

    async Task<IReadOnlyList<RetrievedText>> Send(QueryCase test, DocumentVersion version, CancellationToken cancel)
    {
        using var limit = CancellationTokenSource.CreateLinkedTokenSource(cancel);
        limit.CancelAfter(TimeSpan.FromSeconds(settings.TimeoutSeconds));
        using var request = new HttpRequestMessage(new HttpMethod(settings.Method), Address(test, version));
        if (settings.Body is { } body)
            request.Content = new StringContent(FillBody(JsonNode.Parse(body.GetRawText()), test, version)!.ToJsonString(Json.Lines), Encoding.UTF8, "application/json");
        foreach (var (name, value) in headers)
            request.Headers.TryAddWithoutValidation(name, value);
        try
        {
            using var reply = await client.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, limit.Token);
            if (!reply.IsSuccessStatusCode)
                throw new TargetException($"the application answered with status {(int)reply.StatusCode}");
            await using var stream = await reply.Content.ReadAsStreamAsync(limit.Token);
            return ResponseReader.Read(await ResponseReader.ReadLimited(stream, settings.MaxResponseBytes, limit.Token), settings.Response);
        }
        catch (Exception e) when (e is HttpRequestException or IOException)
        {
            throw new TargetException($"the request failed: {e.Message}");
        }
    }

    /// <summary>Fills in the text values of the body. A value that is only {limit} becomes a number.</summary>
    JsonNode? FillBody(JsonNode? node, QueryCase test, DocumentVersion version) => node switch
    {
        JsonObject o => new JsonObject(o.Select(p => KeyValuePair.Create(p.Key, FillBody(p.Value, test, version)))),
        JsonArray a => new JsonArray(a.Select(n => FillBody(n, test, version)).ToArray()),
        JsonValue v when v.GetValueKind() == JsonValueKind.String => v.GetValue<string>() switch
        {
            "{limit}" => JsonValue.Create(settings.Limit),
            var text => JsonValue.Create(settings.Fill(text, test, version)),
        },
        _ => node?.DeepClone(),
    };
}
