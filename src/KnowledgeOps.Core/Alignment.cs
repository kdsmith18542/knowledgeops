namespace KnowledgeOps.Core;

public enum ChangeKind
{
    Unchanged,
    Moved,
    Edited,
    Added,
    Removed,
    Unclear,
}

/// <summary>
/// What happened to a section. <see cref="Old"/> is null for new text and <see cref="New"/> is null for removed text.
/// An unclear change has one side and lists the sections it may belong to.
/// </summary>
public sealed record SectionChange(ChangeKind Kind, Section? Old, Section? New, string Rule, double? Similarity = null, IReadOnlyList<Section>? Candidates = null);

/// <summary>Pairs the sections of two versions with fixed rules. See docs/05-evidence-compiler.md, section 9.</summary>
public sealed class Alignment
{
    public const string Version = "align-v1";

    /// <summary>Sections at least this similar are the same section, edited. Scores within the margin are unclear.</summary>
    public const double Threshold = 0.60, Margin = 0.05;

    public IReadOnlyList<SectionChange> Changes { get; }

    readonly Dictionary<Section, SectionChange> byOld = new(ReferenceEqualityComparer.Instance);

    public SectionChange For(Section old) => byOld[old];

    public Alignment(Revision oldRevision, Revision newRevision)
    {
        var changes = new List<SectionChange>();
        var oldLeft = new HashSet<Section>(oldRevision.Sections, ReferenceEqualityComparer.Instance);
        var newLeft = new HashSet<Section>(newRevision.Sections, ReferenceEqualityComparer.Instance);

        // A file with the same bytes has the same sections, even when some of them repeat.
        var newByDocument = newRevision.Sections.ToLookup(s => s.Document);
        foreach (var group in oldRevision.Sections.GroupBy(s => s.Document))
            if (oldRevision.Find(group.Key)!.Digest == newRevision.Find(group.Key)?.Digest)
                foreach (var (a, b) in group.Zip(newByDocument[group.Key]))
                    Pair(ChangeKind.Unchanged, a, b, "same_file");

        Match(ChangeKind.Unchanged, "same_place_and_text", s => (s.Document, Path(s), s.Normalized));
        Match(ChangeKind.Moved, "same_text", s => s.Normalized);
        Match(ChangeKind.Edited, "same_place", s => (s.Document, Path(s)));
        MatchSimilar();

        foreach (var s in InOrder(oldRevision, oldLeft))
            Add(new(ChangeKind.Removed, s, null, "no_match"));
        foreach (var s in InOrder(newRevision, newLeft))
            Add(new(ChangeKind.Added, null, s, "no_match"));
        Changes = changes;

        static string Path(Section s) => string.Join('\0', s.HeadingPath);

        static List<Section> InOrder(Revision revision, HashSet<Section> left) => revision.Sections.Where(left.Contains).ToList();

        void Add(SectionChange change)
        {
            changes.Add(change);
            if (change.Old is not null)
                byOld.Add(change.Old, change);
        }

        void Pair(ChangeKind kind, Section a, Section b, string rule, double? similarity = null)
        {
            oldLeft.Remove(a);
            newLeft.Remove(b);
            Add(new(kind, a, b, rule, similarity));
        }

        void Unclear(IReadOnlyList<Section> olds, IReadOnlyList<Section> news, string rule, double? similarity = null)
        {
            foreach (var a in olds)
                if (oldLeft.Remove(a))
                    Add(new(ChangeKind.Unclear, a, null, rule, similarity, news));
            foreach (var b in news)
                if (newLeft.Remove(b))
                    Add(new(ChangeKind.Unclear, null, b, rule, similarity, olds));
        }

        void Match<TKey>(ChangeKind kind, string rule, Func<Section, TKey> key) where TKey : notnull
        {
            var news = InOrder(newRevision, newLeft).ToLookup(key);
            foreach (var group in InOrder(oldRevision, oldLeft).GroupBy(key))
            {
                var olds = group.ToList();
                var matches = news[group.Key].ToList();
                if (matches.Count == 0)
                    continue;
                if (olds.Count == 1 && matches.Count == 1)
                    Pair(kind, olds[0], matches[0], rule);
                else
                    Unclear(olds, matches, rule);
            }
        }

        void MatchSimilar()
        {
            var olds = InOrder(oldRevision, oldLeft).Select(s => (Section: s, Words: Words(s))).ToList();
            var news = InOrder(newRevision, newLeft).Select(s => (Section: s, Words: Words(s))).ToList();
            var scores = new List<(Section Old, Section New, double Score)>();
            foreach (var a in olds)
                foreach (var b in news)
                {
                    var score = Similarity(a.Words, b.Words);
                    if (score >= Threshold - Margin)
                        scores.Add((a.Section, b.Section, score));
                }
            var byOldSection = scores.ToLookup(x => x.Old, ReferenceEqualityComparer.Instance);
            var byNewSection = scores.ToLookup(x => x.New, ReferenceEqualityComparer.Instance);

            // First the clear pairs: each is the other's best match by a margin. What still has a possible match is unclear.
            foreach (var (a, b, score) in scores)
                if (score >= Threshold + Margin
                    && byOldSection[a].All(x => ReferenceEquals(x.New, b) || x.Score <= score - Margin)
                    && byNewSection[b].All(x => ReferenceEquals(x.Old, a) || x.Score <= score - Margin))
                    Pair(ChangeKind.Edited, a, b, "similar_text", Math.Round(score, 3));
            foreach (var group in scores.Where(x => oldLeft.Contains(x.Old) && newLeft.Contains(x.New)).GroupBy(x => x.Old, ReferenceEqualityComparer.Instance).ToList())
                Unclear([group.First().Old], group.OrderByDescending(x => x.Score).Select(x => x.New).ToList(), "similar_text", Math.Round(group.Max(x => x.Score), 3));
        }
    }

    static Dictionary<string, int> Words(Section section)
    {
        var words = new Dictionary<string, int>(StringComparer.Ordinal);
        foreach (var word in section.Flat.Split(' '))
            words[word] = words.GetValueOrDefault(word) + 1;
        return words;
    }

    /// <summary>The share of words two texts have in common, counting repeats: 1 for the same words, 0 for none.</summary>
    static double Similarity(Dictionary<string, int> a, Dictionary<string, int> b)
    {
        int total = a.Values.Sum() + b.Values.Sum(), shared = 0;
        foreach (var (word, count) in a)
            shared += Math.Min(count, b.GetValueOrDefault(word));
        return 2.0 * shared / total;
    }
}
