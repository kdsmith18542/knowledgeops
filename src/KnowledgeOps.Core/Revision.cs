using System.Text;

namespace KnowledgeOps.Core;

public enum ReadStatus
{
    Read,
    Skipped,
    Failed,
}

/// <summary>One file of a document folder. <see cref="Text"/> is empty unless the file was read.</summary>
public sealed record Document(string Path, string? Digest, long SizeBytes, ReadStatus Status, string? Reason, string Text)
{
    public bool IsMarkdown => Path.EndsWith(".md", StringComparison.OrdinalIgnoreCase) || Path.EndsWith(".markdown", StringComparison.OrdinalIgnoreCase);
}

/// <summary>A document folder as it was when it was read. The digest covers every path, status and file hash.</summary>
public sealed record Revision(string Digest, IReadOnlyList<Document> Documents, IReadOnlyList<Section> Sections)
{
    public const string ReaderVersion = "reader-v1";

    /// <summary>Folders left out of every revision. Other files are always listed, with a reason if they were not read.</summary>
    public static readonly IReadOnlyList<string> ExcludedFolders = [".git"];

    static readonly string[] supported = [".md", ".markdown", ".txt"];

    static readonly UTF8Encoding strictUtf8 = new(encoderShouldEmitUTF8Identifier: false, throwOnInvalidBytes: true);

    public Document? Find(string path) => Documents.FirstOrDefault(d => d.Path == path);

    /// <summary>Reads a folder without changing it. Links are never followed, so every path stays inside the folder.</summary>
    public static Revision Read(string folder, long maxFileBytes = 4 * 1024 * 1024)
    {
        var root = Path.GetFullPath(folder);
        if (!Directory.Exists(root))
            throw new DirectoryNotFoundException($"Document folder not found: {folder}");

        var documents = new List<Document>();
        Walk(new DirectoryInfo(root));
        documents.Sort((a, b) => string.CompareOrdinal(a.Path, b.Path));

        var listing = new StringBuilder();
        foreach (var d in documents)
            listing.Append(d.Path).Append('\0').Append(d.Status).Append('\0').Append(d.Digest ?? d.Reason).Append('\n');
        var sections = documents.Where(d => d.Status == ReadStatus.Read).SelectMany(SectionReader.Split).ToList();
        return new Revision(Json.Digest(listing.ToString()), documents, sections);

        string Relative(FileSystemInfo entry) => Path.GetRelativePath(root, entry.FullName).Replace('\\', '/');

        void Walk(DirectoryInfo directory)
        {
            FileSystemInfo[] entries;
            try
            {
                entries = directory.GetFileSystemInfos();
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException && directory.FullName != root)
            {
                documents.Add(new(Relative(directory) + "/", null, 0, ReadStatus.Failed, "folder could not be read", ""));
                return;
            }
            foreach (var entry in entries)
            {
                if (entry.LinkTarget is not null)
                    documents.Add(new(Relative(entry), null, 0, ReadStatus.Skipped, "link", ""));
                else if (entry is DirectoryInfo sub)
                {
                    if (!ExcludedFolders.Contains(sub.Name))
                        Walk(sub);
                }
                else
                    documents.Add(ReadFile((FileInfo)entry));
            }
        }

        Document ReadFile(FileInfo file)
        {
            var path = Relative(file);
            if (!supported.Contains(file.Extension.ToLowerInvariant()))
                return new(path, null, file.Length, ReadStatus.Skipped, "unsupported file type", "");
            if (file.Length > maxFileBytes)
                return new(path, null, file.Length, ReadStatus.Skipped, $"larger than {maxFileBytes} bytes", "");
            try
            {
                var bytes = File.ReadAllBytes(file.FullName);
                var digest = Json.Digest(bytes);
                string text;
                try
                {
                    text = strictUtf8.GetString(bytes);
                }
                catch (DecoderFallbackException)
                {
                    return new(path, digest, bytes.Length, ReadStatus.Failed, "not valid UTF-8", "");
                }
                if (text.Contains('\0'))
                    return new(path, digest, bytes.Length, ReadStatus.Failed, "contains a NUL character", "");
                return new(path, digest, bytes.Length, ReadStatus.Read, null, text.TrimStart('\uFEFF'));
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException)
            {
                return new(path, null, file.Length, ReadStatus.Failed, "file could not be read", "");
            }
        }
    }
}
