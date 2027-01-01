using System.Text.RegularExpressions;
using KnowledgeOps.Core;

namespace KnowledgeOps.Targets;

/// <summary>
/// A small BM25 keyword search over sections, for tests and for trying a check without an application. It is not meant
/// to be a good search.
/// </summary>
sealed partial class Bm25Target(TargetSettings settings, string digest, Revision oldRevision, Revision newRevision) : ITarget
{
    readonly Index old = new(oldRevision), @new = new(newRevision);

    public string Adapter => "bm25";

    public string? Version => settings.Version ?? "bm25-v1";

    public string ConfigurationDigest => digest;

    public int Limit => settings.Limit;

    public bool SupportsPersona => false;

    public Task<TargetResponse> Ask(QueryCase test, DocumentVersion version, CancellationToken cancel) =>
        ResponseReader.Ask(test, version, () => Task.FromResult((version == DocumentVersion.Old ? old : @new).Search(test.Question, settings.Limit)), cancel);

    sealed partial class Index
    {
        const double K1 = 1.2, B = 0.75;

        readonly IReadOnlyList<Section> sections;

        readonly List<Dictionary<string, int>> counts = [];

        readonly Dictionary<string, int> sectionsWith = new(StringComparer.Ordinal);

        readonly double averageLength;

        public Index(Revision revision)
        {
            sections = revision.Sections;
            foreach (var s in sections)
            {
                var words = Words(s.Heading + " " + s.Text).GroupBy(w => w, StringComparer.Ordinal).ToDictionary(g => g.Key, g => g.Count(), StringComparer.Ordinal);
                counts.Add(words);
                foreach (var word in words.Keys)
                    sectionsWith[word] = sectionsWith.GetValueOrDefault(word) + 1;
            }
            averageLength = counts.Count == 0 ? 0 : counts.Average(c => c.Values.Sum());
        }

        public IReadOnlyList<RetrievedText> Search(string question, int limit)
        {
            var words = Words(question).Distinct().ToList();
            return counts.Select((c, i) => (Section: sections[i], Score: Score(c, words)))
                .Where(x => x.Score > 0)
                .OrderByDescending(x => x.Score).ThenBy(x => x.Section.Document, StringComparer.Ordinal).ThenBy(x => x.Section.StartLine)
                .Take(limit)
                .Select((x, i) => new RetrievedText(i + 1, x.Section.Text, x.Section.Document, Math.Round(x.Score, 4)))
                .ToList();
        }

        double Score(Dictionary<string, int> section, List<string> words)
        {
            var length = section.Values.Sum();
            double score = 0;
            foreach (var word in words)
                if (section.TryGetValue(word, out var count))
                {
                    var rarity = Math.Log(1 + (sections.Count - sectionsWith[word] + 0.5) / (sectionsWith[word] + 0.5));
                    score += rarity * count * (K1 + 1) / (count + K1 * (1 - B + B * length / averageLength));
                }
            return score;
        }

        static IEnumerable<string> Words(string text) => Word().Matches(text.ToLowerInvariant()).Select(m => m.Value);

        [GeneratedRegex(@"[\p{L}\p{N}]+")]
        private static partial Regex Word();
    }
}
