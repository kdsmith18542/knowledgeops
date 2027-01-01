namespace KnowledgeOps.Core;

public enum LabelClass
{
    Stable,
    Evolved,
    Added,
    Removed,
    NeedsReview,
}

/// <summary>An anchor matched to both versions, with the section it points to in each.</summary>
public sealed record AnchorMatch(EvidenceAnchor Anchor, LabelClass Class, Section? Old, Section? New, bool QuoteInNew, string Reason);

public sealed record TestLabel(QueryCase Test, LabelClass Class, IReadOnlyList<AnchorMatch> Anchors, string Reason)
{
    /// <summary>Stable tests are the only ones compared across versions.</summary>
    public bool ScoredOnOld => Class == LabelClass.Stable;

    public required bool ScoredOnNew { get; init; }

    /// <summary>A person still has to look at this label before it can be scored.</summary>
    public bool Waiting => !ScoredOnNew && Test.EvidenceAnchors.Count > 0;
}

/// <summary>Decides what a document change did to each test. See docs/07-mutation-and-evaluation.md, section 3.</summary>
public static class LabelMatcher
{
    public static IReadOnlyList<TestLabel> Match(Suite suite, Revision oldRevision, Revision newRevision, Alignment alignment) =>
        suite.Cases.Select(test => Match(test, oldRevision, newRevision, alignment)).ToList();

    static TestLabel Match(QueryCase test, Revision oldRevision, Revision newRevision, Alignment alignment)
    {
        var confirmedOnNew = test.ConfirmedAgainstRevision == newRevision.Digest && newRevision.Digest != oldRevision.Digest;
        var anchors = test.EvidenceAnchors.Select(a => confirmedOnNew ? MatchConfirmed(a) : MatchAnchor(a)).ToList();

        if (anchors.Count == 0)
            return new(test, LabelClass.Stable, anchors, "permission test only") { ScoredOnNew = false };
        if (string.IsNullOrWhiteSpace(test.ConfirmedBy))
            return new(test, LabelClass.NeedsReview, anchors, "nobody has confirmed this label") { ScoredOnNew = false };
        if (test.ConfirmedAgainstRevision is { } digest && digest != oldRevision.Digest && digest != newRevision.Digest)
            return new(test, LabelClass.NeedsReview, anchors, "confirmed against another version of the documents") { ScoredOnNew = false };

        var worst = anchors.MinBy(a => a.Class switch
        {
            LabelClass.NeedsReview => 0,
            LabelClass.Removed => 1,
            LabelClass.Evolved => 2,
            LabelClass.Added => 3,
            _ => 4,
        })!;
        var scored = worst.Class is LabelClass.Stable or LabelClass.Added || worst.Class == LabelClass.Evolved && confirmedOnNew;
        return new(test, worst.Class, anchors, worst.Reason) { ScoredOnNew = scored };

        AnchorMatch MatchAnchor(EvidenceAnchor anchor)
        {
            var olds = Find(oldRevision, anchor);
            if (olds.Count > 1)
                return new(anchor, LabelClass.NeedsReview, null, null, false, "the quote matches more than one section of the old version");
            if (olds.Count == 0)
            {
                var news = Find(newRevision, anchor);
                return news.Count == 1
                    ? new(anchor, LabelClass.Added, null, news[0], true, "the quote is only in the new version")
                    : new(anchor, LabelClass.NeedsReview, null, null, false, "the quote was not found in that section of the old version");
            }

            var change = alignment.For(olds[0]);
            var inNew = change.New is { } target && Has(target, anchor);
            if (change.Kind is ChangeKind.Removed or ChangeKind.Unclear && newRevision.Find(olds[0].Document) is { Status: not ReadStatus.Read } unread)
                return new(anchor, LabelClass.NeedsReview, olds[0], null, false, $"{unread.Path} was not read in the new version: {unread.Reason}");
            return change.Kind switch
            {
                ChangeKind.Unchanged => new(anchor, LabelClass.Stable, change.Old, change.New, inNew, "the section did not change"),
                ChangeKind.Moved => new(anchor, LabelClass.Stable, change.Old, change.New, inNew, $"the section moved to {change.New!.Location}"),
                ChangeKind.Edited => new(anchor, LabelClass.Evolved, change.Old, change.New, inNew,
                    inNew ? "the section was edited, but the quoted text is still there" : "the section was edited and the quoted text changed"),
                ChangeKind.Removed => new(anchor, LabelClass.Removed, change.Old, null, false, "the section is gone"),
                _ => new(anchor, LabelClass.NeedsReview, change.Old, null, false, "the section may match several sections of the new version, or only partly match one"),
            };
        }

        AnchorMatch MatchConfirmed(EvidenceAnchor anchor)
        {
            var news = Find(newRevision, anchor);
            if (news.Count != 1)
                return new(anchor, LabelClass.NeedsReview, null, null, false, "the confirmed quote does not match exactly one section of the new version");
            var change = alignment.Changes.First(c => ReferenceEquals(c.New, news[0]));
            return change.Kind switch
            {
                ChangeKind.Unchanged or ChangeKind.Moved => new(anchor, LabelClass.Stable, change.Old, change.New, true, "the section did not change"),
                ChangeKind.Edited => new(anchor, LabelClass.Evolved, change.Old, change.New, true, "the section was edited and its label was confirmed again"),
                _ => new(anchor, LabelClass.Added, null, change.New, true, "the label was confirmed against the new version"),
            };
        }
    }

    static List<Section> Find(Revision revision, EvidenceAnchor anchor) =>
        revision.Sections.Where(s => s.Document == anchor.Document && s.HasPath(anchor.HeadingPath) && Has(s, anchor)).ToList();

    static bool Has(Section section, EvidenceAnchor anchor) => section.Flat.Contains(TextRules.Flatten(anchor.Quote!), StringComparison.Ordinal);
}
