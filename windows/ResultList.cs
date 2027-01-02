using Microsoft.UI.Xaml.Controls;

namespace Desktop;

/// <summary>The finished files: what became of each picture, and ways to take it along.</summary>
public sealed partial class ResultList : StackPanel
{
    public ResultList() => Spacing = 16;

    /// <param name="make">For an outcome that wasn't there yet.</param>
    internal void Show(Outcome[] outcomes, bool outdated, Func<Outcome, ResultRow> make)
    {
        // They come one after the other, or all are new. One with the same number is the same
        var kept = Children.Zip(outcomes).TakeWhile(both => ((ResultRow)both.First).Outcome.Id == both.Second.Id).Count();
        while (Children.Count > kept) Children.RemoveAt(kept);
        foreach (var outcome in outcomes[kept..]) Children.Add(make(outcome));
        foreach (var row in Children.Cast<ResultRow>()) row.IsOutdated = outdated;
    }
}
