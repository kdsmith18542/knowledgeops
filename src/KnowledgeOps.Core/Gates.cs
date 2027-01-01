namespace KnowledgeOps.Core;

public enum Outcome
{
    Pass,
    Fail,
    Incomplete,
}

public enum GateResult
{
    Passed,
    Failed,
    Incomplete,
}

public sealed record Gate(string Id, string Severity, double Threshold, double Value, int Tests, GateResult Result, string? Detail = null);

/// <summary>The limits from docs/12-research-and-benchmark-plan.md, section 6.</summary>
public sealed record Thresholds
{
    public double RecallDrop { get; init; } = 0.02;

    public double WaitingShare { get; init; } = 0.10;
}

/// <summary>Recall on stable tests for both versions, with a 95% interval for the drop from old to new.</summary>
public sealed record Comparison(int Tests, int Sections, double OldRecall, double NewRecall, double OldMrr, double NewMrr, double Drop, double DropLow, double DropHigh);

public static class Statistics
{
    public const int Resamples = 10_000;

    public const ulong Seed = 20261231;

    /// <summary>
    /// A paired bootstrap of the mean. Questions about the same section stand or fall together, so whole sections are
    /// drawn. The seed is fixed, so the same numbers always give the same interval.
    /// </summary>
    public static (double Low, double High) Interval(IReadOnlyList<(string Section, double Difference)> values)
    {
        var groups = values.GroupBy(v => v.Section, StringComparer.Ordinal).OrderBy(g => g.Key, StringComparer.Ordinal)
            .Select(g => (Sum: g.Sum(v => v.Difference), Count: g.Count())).ToArray();
        if (groups.Length == 0)
            return (0, 0);
        var means = new double[Resamples];
        var state = Seed;
        for (var i = 0; i < Resamples; i++)
        {
            double sum = 0;
            var count = 0;
            for (var j = 0; j < groups.Length; j++)
            {
                var g = groups[(int)(Next() % (ulong)groups.Length)];
                sum += g.Sum;
                count += g.Count;
            }
            means[i] = sum / count;
        }
        Array.Sort(means);
        return (means[(int)(Resamples * 0.025)], means[(int)(Resamples * 0.975) - 1]);

        // SplitMix64, written out so that the result does not depend on the .NET version.
        ulong Next()
        {
            var z = state += 0x9E3779B97F4A7C15;
            z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9;
            z = (z ^ (z >> 27)) * 0x94D049BB133111EB;
            return z ^ (z >> 31);
        }
    }
}
