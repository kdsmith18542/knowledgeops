using System.ComponentModel;
using System.Diagnostics;
using KnowledgeOps.Core;

namespace KnowledgeOps.Targets;

/// <summary>Starts a program for each question and reads JSON from its output.</summary>
sealed class CommandTarget(TargetSettings settings, string digest) : ITarget
{
    public string Adapter => "command";

    public string? Version => settings.Version;

    public string ConfigurationDigest => digest;

    public int Limit => settings.Limit;

    public bool SupportsPersona => settings.Uses("persona", settings.Command);

    public Task<TargetResponse> Ask(QueryCase test, DocumentVersion version, CancellationToken cancel) =>
        ResponseReader.Ask(test, version, () => Run(test, version, cancel), cancel);

    async Task<IReadOnlyList<RetrievedText>> Run(QueryCase test, DocumentVersion version, CancellationToken cancel)
    {
        var arguments = new List<string>();
        foreach (var template in settings.Command)
        {
            var argument = settings.Fill(template, test, version);
            // A test must not be able to switch on an option of the program.
            if (argument.StartsWith('-') && !template.StartsWith('-'))
                throw new TargetException("the question or persona starts with '-' and would be read as an option");
            if (argument.Contains('\0'))
                throw new TargetException("the question or persona contains a NUL character");
            arguments.Add(argument);
        }
        using var process = new Process
        {
            StartInfo = new(arguments[0], arguments.Skip(1)) { RedirectStandardInput = true, RedirectStandardOutput = true, RedirectStandardError = true, UseShellExecute = false, CreateNoWindow = true },
        };
        using var limit = CancellationTokenSource.CreateLinkedTokenSource(cancel);
        limit.CancelAfter(TimeSpan.FromSeconds(settings.TimeoutSeconds));
        try
        {
            process.Start();
        }
        catch (Win32Exception e)
        {
            throw new TargetException($"{arguments[0]} could not be started: {e.Message}");
        }
        try
        {
            process.StandardInput.Close();
            var errors = ReadStart(process.StandardError.BaseStream, limit.Token);
            var output = await ResponseReader.ReadLimited(process.StandardOutput.BaseStream, settings.MaxResponseBytes, limit.Token).WaitAsync(limit.Token);
            await process.WaitForExitAsync(limit.Token);
            if (process.ExitCode != 0)
                throw new TargetException($"{arguments[0]} ended with exit code {process.ExitCode}: {await errors.WaitAsync(limit.Token)}");
            return ResponseReader.Read(output, settings.Response);
        }
        finally
        {
            try
            {
                process.Kill(entireProcessTree: true);
            }
            catch (Exception e) when (e is InvalidOperationException or Win32Exception or AggregateException)
            {
                // It had already ended.
            }
        }
    }

    /// <summary>Reads everything, so that the program never waits, and keeps the first 500 characters.</summary>
    static async Task<string> ReadStart(Stream stream, CancellationToken cancel)
    {
        var start = new MemoryStream();
        var chunk = new byte[4096];
        int count;
        try
        {
            while ((count = await stream.ReadAsync(chunk, cancel)) > 0)
                start.Write(chunk, 0, (int)Math.Min(count, 500 - start.Length));
        }
        catch (Exception e) when (e is OperationCanceledException or IOException or ObjectDisposedException)
        {
            // What was read so far is enough.
        }
        return TextRules.Flatten(System.Text.Encoding.UTF8.GetString(start.ToArray()));
    }
}
