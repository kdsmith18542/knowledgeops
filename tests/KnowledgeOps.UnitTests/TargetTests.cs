using System.Net;
using System.Net.Sockets;
using System.Text;
using KnowledgeOps.Core;
using KnowledgeOps.Targets;

namespace KnowledgeOps.UnitTests;

public sealed class TargetTests : IDisposable
{
    readonly Folders folders = new();

    public void Dispose() => folders.Dispose();

    static readonly string fakeApp = System.Text.Json.JsonSerializer.Serialize(Path.Combine(AppContext.BaseDirectory, "KnowledgeOps.FakeApp.dll"));

    const string Mapping = """ "response": { "results": "hits", "text": "record.body", "document": "record.title", "document_pattern": "^(.+) \\[lines", "score": "score" } """;

    static QueryCase Case(string question = "how often?", string? persona = null) => new() { QueryCaseId = "q", Question = question, Persona = persona };

    ITarget Open(string json)
    {
        var folder = folders.Write("target", ("target.json", json));
        return TargetSettings.Open(Path.Combine(folder, "target.json"),
            folders.Read("old", ("a.md", "# Cleaning\nClean the pump every month.\n# Price\nIt costs ten.\n")), folders.Read("new", ("a.md", "# Cleaning\nClean the pump every week.\n")));
    }

    ITarget Command(string arguments, string more = "") =>
        Open($$"""{ "adapter": "command", "command": ["dotnet", {{fakeApp}}, {{arguments}}], "old": { "index": "one" }, "new": { "index": "two" }, {{more}} {{Mapping}} }""");

    static Task<TargetResponse> Ask(ITarget target, QueryCase? test = null, DocumentVersion version = DocumentVersion.New) =>
        target.Ask(test ?? Case(), version, TestContext.Current.CancellationToken);

    [Fact]
    public async Task A_command_gets_each_value_as_one_argument()
    {
        var target = Command(""" "echo", "{question}", "{persona}", "{version}", "{index}", "{limit}" """);
        var response = await Ask(target, Case("a \"b\" $(c) {index}", "guest"));
        Assert.Equal((ResponseStatus.Ok, null), (response.Status, response.Error));
        Assert.Equal(new RetrievedText(1, "a \"b\" $(c) {index}|guest|new|two|5", "guide.md", 0.5), Assert.Single(response.Results));
        Assert.Equal("how often?||old|one|5", (await Ask(target, version: DocumentVersion.Old)).Results[0].Text);
        Assert.True(target.SupportsPersona);
    }

    [Theory]
    [InlineData("fail", "exit code 7: the index is missing")]
    [InlineData("flood", "larger than 1000 bytes")]
    [InlineData("hang", "took too long")]
    [InlineData("text", "not valid JSON")]
    public async Task A_command_that_goes_wrong_gives_a_failed_response(string mode, string error)
    {
        var response = await Ask(Command($""" "{mode}", "{"{question}"}", "{"{index}"}" """, """ "max_response_bytes": 1000, "timeout_seconds": 2, """));
        Assert.Equal(ResponseStatus.Failed, response.Status);
        Assert.Contains(error, response.Error);
    }

    [Fact]
    public async Task A_question_can_not_become_an_option()
    {
        var response = await Ask(Command(""" "echo", "{question}", "{index}" """), Case("--delete-everything"));
        Assert.Contains("read as an option", response.Error);
    }

    [Fact]
    public async Task A_program_that_does_not_exist_gives_a_failed_response()
    {
        var response = await Ask(Open("""{ "adapter": "command", "command": ["no-such-program-here", "{question}", "{version}"] }"""));
        Assert.Contains("could not be started", response.Error);
    }

    [Theory]
    [InlineData("""{ "adapter": "command", "command": ["x", "{version}"] }""", "nothing uses {question}")]
    [InlineData("""{ "adapter": "command", "command": ["x", "{question}"] }""", "same index")]
    [InlineData("""{ "adapter": "command", "command": ["x", "{question}", "{db}"] }""", "{db} is not defined")]
    [InlineData("""{ "adapter": "command", "command": ["x", "{question}", "{db}"], "old": { "db": "1" } }""", "same names")]
    [InlineData("""{ "adapter": "http", "url": "file:///{question}/{version}" }""", "http://")]
    [InlineData("""{ "adapter": "http", "url": "http://x/{question}/{version}", "headers_from_environment": { "Authorization": "KO_NOT_SET" } }""", "KO_NOT_SET is not set")]
    [InlineData("""{ "adapter": "bm25", "limits": 3 }""", "limits")]
    [InlineData("""{ "adapter": "bm25", "limit": 0 }""", "limit must be")]
    [InlineData("""{ "adapter": "command", "command": ["x", "{question}", "{version}"], "response": { "document_pattern": "(" } }""", "document_pattern")]
    public void Wrong_settings_are_explained(string json, string message) =>
        Assert.Contains(message, Assert.Throws<InvalidDataException>(() => Open(json)).Message);

    [Fact]
    public async Task Http_sends_json_and_reads_the_reply()
    {
        using var server = new Server(HttpStatusCode.OK, """[{ "text": "found" }]""");
        var target = Open($$"""{ "adapter": "http", "url": "{{server.Address}}{version}?q={question}", "body": { "q": "{question}", "k": "{limit}", "deep": ["{persona}", true] } }""");
        var response = await Ask(target, Case("a&b \"c\"", "guest"));
        Assert.Null(response.Error);
        Assert.Equal(new RetrievedText(1, "found"), Assert.Single(response.Results));
        Assert.Equal(["document"], response.Missing);
        var request = await server.Request;
        Assert.StartsWith("POST /new?q=a%26b%20%22c%22 ", request);
        Assert.EndsWith("""{"q":"a&b \"c\"","k":5,"deep":["guest",true]}""", request);
    }

    [Theory]
    [InlineData(HttpStatusCode.InternalServerError, "[]", "status 500")]
    [InlineData(HttpStatusCode.Redirect, "[]", "status 302")]
    [InlineData(HttpStatusCode.OK, "{}", "not a list")]
    [InlineData(HttpStatusCode.OK, "[{}]", "result 1 has no text")]
    public async Task An_http_reply_that_can_not_be_used_gives_a_failed_response(HttpStatusCode status, string body, string error)
    {
        using var server = new Server(status, body);
        Assert.Contains(error, (await Ask(Open($$"""{ "adapter": "http", "method": "GET", "url": "{{server.Address}}{version}?q={question}" }"""))).Error);
    }

    [Fact]
    public async Task Bm25_finds_the_section_in_its_own_version()
    {
        var target = Open("""{ "adapter": "bm25", "limit": 1 }""");
        Assert.Equal("Clean the pump every month.", Assert.Single((await Ask(target, Case("When to clean the pump?"), DocumentVersion.Old)).Results).Text);
        Assert.Equal("Clean the pump every week.", Assert.Single((await Ask(target, Case("When to clean the pump?"))).Results).Text);
        Assert.Empty((await Ask(target, Case("zebra"))).Results);
    }

    [Theory]
    [InlineData("how often?", "new", null, null)]
    [InlineData("how many?", "new", null, "another question")]
    [InlineData("how often?", "old", null, "no response was saved")]
    [InlineData("how often?", "new", "sha256:0", "other documents")]
    public async Task Saved_responses_are_used_only_for_the_same_question_and_documents(string question, string version, string? digest, string? error)
    {
        folders.Write("target", ("saved.jsonl", $$"""{ "query_case_id": "q", "question": "{{question}}", "document_version": "{{version}}", "document_digest": {{(digest is null ? "null" : $"\"{digest}\"")}}, "status": "ok", "results": [{ "rank": 1, "text": "found" }] }""" + "\n"));
        var response = await Ask(Open("""{ "adapter": "saved", "file": "saved.jsonl" }"""));
        if (error is null)
            Assert.Equal("found", Assert.Single(response.Results).Text);
        else
            Assert.Contains(error, response.Error);
    }

    /// <summary>Answers one request and keeps it.</summary>
    sealed class Server : IDisposable
    {
        readonly TcpListener listener = new(IPAddress.Loopback, 0);

        public string Address { get; }

        public Task<string> Request { get; }

        public Server(HttpStatusCode status, string body)
        {
            listener.Start();
            Address = $"http://127.0.0.1:{((IPEndPoint)listener.LocalEndpoint).Port}/";
            Request = Serve(status, body);
        }

        async Task<string> Serve(HttpStatusCode status, string body)
        {
            using var client = await listener.AcceptTcpClientAsync();
            await using var stream = client.GetStream();
            var request = "";
            var buffer = new byte[4096];
            while (!Complete(request))
                request += Encoding.UTF8.GetString(buffer, 0, await stream.ReadAsync(buffer));
            await stream.WriteAsync(Encoding.UTF8.GetBytes($"HTTP/1.1 {(int)status} X\r\nLocation: /elsewhere\r\nContent-Length: {body.Length}\r\nConnection: close\r\n\r\n{body}"));
            return request;
        }

        static bool Complete(string request)
        {
            var end = request.IndexOf("\r\n\r\n", StringComparison.Ordinal);
            if (end < 0)
                return false;
            var length = request.Split("\r\n").FirstOrDefault(l => l.StartsWith("Content-Length:", StringComparison.OrdinalIgnoreCase));
            return length is null || request.Length >= end + 4 + int.Parse(length["Content-Length:".Length..]);
        }

        public void Dispose() => listener.Dispose();
    }
}
