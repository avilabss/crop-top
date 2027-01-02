using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.Foundation;
using Windows.System;

namespace Desktop;

/// <summary>Choices beside each other, all as wide as the widest: four in a row, or fewer where large text needs the room.</summary>
public sealed partial class ChipPanel : Panel
{
    private const int Most = 4;
    private const double Gap = 6;

    public ChipPanel()
    {
        // One stop for the Tab key, and the arrow keys within
        TabFocusNavigation = KeyboardNavigationMode.Once;
        PreviewKeyDown += MoveFocus;
    }

    /// <summary>By hand, and before the buttons get the key: a RadioButton keeps the arrow keys to itself, and moves nothing in a panel like this.</summary>
    private void MoveFocus(object sender, KeyRoutedEventArgs args)
    {
        var from = Children.IndexOf((UIElement)args.OriginalSource);
        var to = args.Key switch
        {
            VirtualKey.Left => from - 1,
            VirtualKey.Right => from + 1,
            VirtualKey.Up => from - columns,
            VirtualKey.Down => from + columns,
            _ => -1,
        };
        if (from < 0 || to < 0 || to >= Children.Count) return;
        args.Handled = true;
        Children[to].Focus(FocusState.Keyboard);
    }

    private int columns = Most;
    private double[] heights = [];

    protected override Size MeasureOverride(Size room)
    {
        var free = new Size(double.PositiveInfinity, double.PositiveInfinity);
        foreach (var chip in Children) chip.Measure(free);
        var widest = Children.Max(chip => chip.DesiredSize.Width);
        columns = Math.Clamp((int)((room.Width + Gap) / (widest + Gap)), 1, Most);
        heights = [.. Children.Chunk(columns).Select(row => row.Max(chip => chip.DesiredSize.Height))];
        return new(double.IsInfinity(room.Width) ? columns * (widest + Gap) - Gap : room.Width, heights.Sum() + Gap * (heights.Length - 1));
    }

    protected override Size ArrangeOverride(Size room)
    {
        var width = (room.Width - Gap * (columns - 1)) / columns;
        var top = 0.0;
        foreach (var (row, chips) in Children.Chunk(columns).Index())
        {
            foreach (var (column, chip) in chips.Index()) chip.Arrange(new(column * (width + Gap), top, width, heights[row]));
            top += heights[row] + Gap;
        }
        return room;
    }
}
