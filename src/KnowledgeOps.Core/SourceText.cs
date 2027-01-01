using System.Text.RegularExpressions;

namespace KnowledgeOps.Core;

public enum TextOrigin
{
    Both,
    OldOnly,
    NewOnly,
    Neither,
}

/// <summary>A piece of returned text and the version it can be found in.</summary>
public sealed record TextPiece(string Text, TextOrigin Origin);

/// <summary>Finds which version of the documents a returned text comes from.</summary>
public sealed partial class SourceText(Revision oldRevision, Revision newRevision)
{
    /// <summary>Shorter pieces, such as a heading or a table border, are too common to say where they are from.</summary>
    public const int MinimumLength = 20;

    readonly Dictionary<string, string> oldTexts = Flatten(oldRevision), newTexts = Flatten(newRevision);

    readonly Dictionary<string, TextOrigin> known = new(StringComparer.Ordinal);

    static Dictionary<string, string> Flatten(Revision revision) =>
        revision.Documents.Where(d => d.Status == ReadStatus.Read).ToDictionary(d => d.Path, d => TextRules.Flatten(d.Text), StringComparer.Ordinal);

    /// <summary>
    /// Splits a returned text into paragraphs and looks each one up. A paragraph found in neither version is looked up
    /// line by line, because an application may add a line of its own or cut the text short.
    /// </summary>
    public IReadOnlyList<TextPiece> Pieces(string text)
    {
        var pieces = new List<TextPiece>();
        foreach (var paragraph in BlankLine().Split(text.ReplaceLineEndings("\n")))
        {
            var flat = TextRules.Flatten(paragraph);
            if (flat.Length < MinimumLength)
                continue;
            var origin = Origin(flat);
            if (origin != TextOrigin.Neither || !paragraph.Trim().Contains('\n'))
                pieces.Add(new(flat, origin));
            else
                pieces.AddRange(paragraph.Split('\n').Select(TextRules.Flatten).Where(l => l.Length >= MinimumLength).Select(l => new TextPiece(l, Origin(l))));
        }
        return pieces;
    }

    public bool IsFrom(string document, string piece) =>
        oldTexts.TryGetValue(document, out var a) && a.Contains(piece, StringComparison.Ordinal)
        || newTexts.TryGetValue(document, out var b) && b.Contains(piece, StringComparison.Ordinal);

    TextOrigin Origin(string flat)
    {
        if (known.TryGetValue(flat, out var origin))
            return origin;
        var (inOld, inNew) = (oldTexts.Values.Any(Has), newTexts.Values.Any(Has));
        return known[flat] = (inOld, inNew) switch
        {
            (true, true) => TextOrigin.Both,
            (true, false) => TextOrigin.OldOnly,
            (false, true) => TextOrigin.NewOnly,
            _ => TextOrigin.Neither,
        };

        bool Has(string document) => document.Contains(flat, StringComparison.Ordinal);
    }

    [GeneratedRegex(@"\n[ \t]*\n")]
    private static partial Regex BlankLine();
}
