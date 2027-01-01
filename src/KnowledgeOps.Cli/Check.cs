using System.Reflection;
using System.Text.Json;
using KnowledgeOps.Core;
using KnowledgeOps.Targets;

namespace KnowledgeOps.Cli;

/// <summary>The files written by a check. See docs/08-knowledge-release.md.</summary>
public static class Check
{
    public static string SoftwareVersion { get; } = typeof(Check).Assembly.GetCustomAttribute<AssemblyInformationalVersionAttribute>()!.InformationalVersion;

    public static async Task<Outcome> Run(string oldFolder, string newFolder, string suiteFile, string targetFile, string outputFolder, TextWriter output, CancellationToken cancel = default)
    {
        var destination = Path.GetFullPath(outputFolder);
        if (Path.Exists(destination))
            throw new InvalidDataException($"{outputFolder} already exists; a check never overwrites an earlier one");

        var started = DateTimeOffset.UtcNow;
        var oldRevision = Revision.Read(oldFolder);
        var newRevision = Revision.Read(newFolder);
        var suite = Suite.Load(suiteFile);
        var target = TargetSettings.Open(targetFile, oldRevision, newRevision);
        var alignment = new Alignment(oldRevision, newRevision);
        var labels = LabelMatcher.Match(suite, oldRevision, newRevision, alignment);

        var responses = new List<TargetResponse>();
        foreach (var test in suite.Cases)
            foreach (var (version, revision) in new[] { (DocumentVersion.Old, oldRevision), (DocumentVersion.New, newRevision) })
                responses.Add(await target.Ask(test, version, cancel) with { DocumentVersion = version, DocumentDigest = revision.Digest });

        var evaluation = Evaluator.Evaluate(alignment, labels, responses, new SourceText(oldRevision, newRevision), target.Limit, target.SupportsPersona, new Thresholds());
        var limitations = evaluation.Limitations.ToList();
        if (target.Version is null)
            limitations.Add("the target file does not give the application's version, so this result applies only to the saved responses");
        foreach (var (name, revision) in new[] { ("old", oldRevision), ("new", newRevision) })
            if (revision.Documents.Count(d => d.Status != ReadStatus.Read) is > 0 and var count)
                limitations.Add($"{count} files of the {name} version were not read; the manifest lists them");
        evaluation = evaluation with { Limitations = limitations };

        var responseLines = string.Concat(responses.Select(r => JsonSerializer.Serialize(r, Json.Lines) + "\n"));
        var contents = new
        {
            Inputs = new
            {
                OldRevision = View(oldRevision),
                NewRevision = View(newRevision),
                Suite = new { suite.Digest, Tests = suite.Cases.Count },
            },
            Rules = new { Reader = Revision.ReaderVersion, SectionAlignment = Alignment.Version, Evaluator = Evaluator.Version },
            Target = new { target.Adapter, ReportedVersion = target.Version, target.ConfigurationDigest, target.Limit },
            Software = new { PlatformVersion = SoftwareVersion },
            Limitations = limitations,
        };
        // The same inputs always give the same release ID.
        var releaseId = "rel_" + Json.Digest(JsonSerializer.Serialize(contents, Json.Lines))["sha256:".Length..][..16];
        var manifest = JsonSerializer.Serialize(new { Json.SchemaVersion, ReleaseId = releaseId, contents.Inputs, contents.Rules, contents.Target, contents.Software, contents.Limitations }, Json.Indented) + "\n";
        var result = JsonSerializer.Serialize(new
        {
            Json.SchemaVersion,
            CheckId = "chk_" + Guid.NewGuid().ToString("N")[..16],
            ReleaseId = releaseId,
            ManifestDigest = Json.Digest(manifest),
            StartedAt = started,
            FinishedAt = DateTimeOffset.UtcNow,
            evaluation.Outcome,
            ExitCode = (int)evaluation.Outcome,
            TargetResponsesDigest = Json.Digest(responseLines),
            TestCounts = Report.Counts(evaluation),
            evaluation.Gates,
            StableComparison = evaluation.Comparison,
            evaluation.Findings,
            Tests = evaluation.Tests.Select(t => new
            {
                t.Test.QueryCaseId,
                Label = t.Label.Class,
                t.Label.Reason,
                t.Label.Waiting,
                t.NotRun,
                t.OldRecall,
                t.NewRecall,
                t.OldRank,
                t.NewRank,
                Anchors = t.Label.Anchors.Select(a => new { a.Class, Old = a.Old?.Location, New = a.New?.Location, a.QuoteInNew }),
            }),
            UncoveredChanges = evaluation.Uncovered.Select(c => new { c.Kind, Old = c.Old?.Location, New = c.New?.Location }),
            evaluation.Limitations,
        }, Json.Indented) + "\n";

        // Everything is written beside the destination first, so that a folder with this name is always complete.
        var parent = Path.GetDirectoryName(destination)!;
        Directory.CreateDirectory(parent);
        var temporary = Path.Combine(parent, $".{Path.GetFileName(destination)}-{Guid.NewGuid():N}");
        Directory.CreateDirectory(temporary);
        try
        {
            File.WriteAllText(Path.Combine(temporary, "manifest.json"), manifest);
            File.WriteAllText(Path.Combine(temporary, "check-result.json"), result);
            File.WriteAllText(Path.Combine(temporary, "responses.jsonl"), responseLines);
            File.WriteAllText(Path.Combine(temporary, "report.md"), Report.Write(evaluation, releaseId, target));
            Directory.Move(temporary, destination);
        }
        catch
        {
            Directory.Delete(temporary, recursive: true);
            throw;
        }
        Report.Summary(evaluation, output);
        output.WriteLine($"Report: {Path.Combine(outputFolder, "report.md")}");
        return evaluation.Outcome;
    }

    static object View(Revision revision) => new
    {
        revision.Digest,
        Documents = revision.Documents.Count(d => d.Status == ReadStatus.Read),
        NotRead = revision.Documents.Where(d => d.Status != ReadStatus.Read).Select(d => new { d.Path, d.Status, d.Reason }),
    };
}
