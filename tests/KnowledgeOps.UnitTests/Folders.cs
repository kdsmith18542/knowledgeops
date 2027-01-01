using KnowledgeOps.Core;

namespace KnowledgeOps.UnitTests;

/// <summary>Document folders in a temporary place, deleted after the test.</summary>
public sealed class Folders : IDisposable
{
    public string Root { get; } = Directory.CreateTempSubdirectory("knowledgeops-").FullName;

    public string Write(string name, params (string Path, string Text)[] files)
    {
        var folder = Path.Combine(Root, name);
        Directory.CreateDirectory(folder);
        foreach (var (path, text) in files)
        {
            var file = Path.Combine(folder, path);
            Directory.CreateDirectory(Path.GetDirectoryName(file)!);
            File.WriteAllText(file, text);
        }
        return folder;
    }

    public Revision Read(string name, params (string Path, string Text)[] files) => Revision.Read(Write(name, files));

    public void Dispose() => Directory.Delete(Root, recursive: true);
}
