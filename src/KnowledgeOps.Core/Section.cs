using System.Text;
using System.Text.RegularExpressions;

namespace KnowledgeOps.Core;

/// <summary>
/// The text under one heading, without the heading itself. Lines are 1-based and inclusive. A heading with no text of its
/// own gives no section.
/// </summary>
public sealed record Section(string Document, IReadOnlyList<string> HeadingPath, int StartLine, int EndLine, string Text)
{
    /// <summary>The text compared between versions: line wrapping and repeated spaces are ignored, except in fenced code.</summary>
    public string Normalized { get; } = TextRules.Normalize(Text);

    /// <summary>The text searched for quotes, with every run of white space as one space.</summary>
    public string Flat { get; } = TextRules.Flatten(Text);

    public string Location => $"{Document}:{StartLine}";

    public string Heading => HeadingPath.Count == 0 ? "(before the first heading)" : string.Join(" > ", HeadingPath);

    public bool HasPath(IReadOnlyList<string> path) => HeadingPath.SequenceEqual(path, StringComparer.Ordinal);
}

public static partial class TextRules
{
    public static string Flatten(string text) => WhiteSpace().Replace(text, " ").Trim();

    public static string Normalize(string text)
    {
        var result = new StringBuilder();
        var prose = new StringBuilder();
        var fence = new Fence();
        foreach (var line in text.ReplaceLineEndings("\n").Split('\n'))
        {
            if (fence.Contains(line))
            {
                Flush();
                result.Append(line.TrimEnd()).Append('\n');
            }
            else
                prose.Append(line).Append('\n');
        }
        Flush();
        return result.ToString().Trim('\n');

        void Flush()
        {
            var flat = Flatten(prose.ToString());
            if (flat.Length > 0)
                result.Append(flat).Append('\n');
            prose.Clear();
        }
    }

    /// <summary>Follows fenced code blocks line by line.</summary>
    internal struct Fence
    {
        char mark;
        int length;

        /// <summary>True for the lines of a fenced code block, including the lines that open and close it.</summary>
        public bool Contains(string line)
        {
            var text = line.TrimStart();
            var run = text.Length > 0 && text[0] is '`' or '~' ? text.TakeWhile(c => c == text[0]).Count() : 0;
            if (length > 0)
            {
                if (run >= length && text[0] == mark && text[run..].Trim().Length == 0)
                    length = 0;
                return true;
            }
            // A line such as ```code``` is inline code, not a fence.
            if (run < 3 || text[0] == '`' && text.IndexOf('`', run) >= 0)
                return false;
            (mark, length) = (text[0], run);
            return true;
        }
    }

    [GeneratedRegex(@"\s+")]
    private static partial Regex WhiteSpace();
}

public static partial class SectionReader
{
    public static IEnumerable<Section> Split(Document document)
    {
        var lines = document.Text.ReplaceLineEndings("\n").Split('\n');
        if (!document.IsMarkdown)
            return Make([], 0, lines.Length);

        var sections = new List<Section>();
        var path = new List<(int Level, string Title)>();
        var fence = new TextRules.Fence();
        var start = 0;
        for (var i = 0; i < lines.Length; i++)
        {
            if (fence.Contains(lines[i]))
                continue;
            var atx = AtxHeading().Match(lines[i]);
            if (atx.Success)
            {
                Close(i);
                Open(atx.Groups[1].Length, atx.Groups[2].Value, i + 1);
            }
            else if (i > start && Underline().IsMatch(lines[i]) && IsParagraphLine(lines[i - 1]) && (i - 1 == start || lines[i - 2].Trim().Length == 0))
            {
                // A one-line paragraph underlined with === or --- is a heading too.
                Close(i - 1);
                Open(lines[i].TrimStart()[0] == '=' ? 1 : 2, lines[i - 1], i + 1);
            }
        }
        Close(lines.Length);
        return sections;

        void Close(int end) => sections.AddRange(Make(path.ConvertAll(p => p.Title), start, end));

        void Open(int level, string title, int next)
        {
            path.RemoveAll(p => p.Level >= level);
            path.Add((level, TextRules.Flatten(title)));
            start = next;
        }

        IEnumerable<Section> Make(IReadOnlyList<string> headings, int first, int end)
        {
            while (first < end && lines[first].Trim().Length == 0) first++;
            while (end > first && lines[end - 1].Trim().Length == 0) end--;
            return first == end ? [] : [new(document.Path, headings, first + 1, end, string.Join('\n', lines[first..end]))];
        }
    }

    static bool IsParagraphLine(string line) => line.Trim().Length > 0 && !NotParagraph().IsMatch(line);

    [GeneratedRegex(@"^ {0,3}(#{1,6})(?:[ \t]+(.*?))?(?:[ \t]+#+)?[ \t]*$")]
    private static partial Regex AtxHeading();

    [GeneratedRegex(@"^ {0,3}(?:=+|-{2,})[ \t]*$")]
    private static partial Regex Underline();

    // Lists, quotes, tables and indented code can't be the text of an underlined heading.
    [GeneratedRegex(@"^(?: {4}|\t| {0,3}(?:[-*+>|]|\d+[.)]\s|---))")]
    private static partial Regex NotParagraph();
}
