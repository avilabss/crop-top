using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;

namespace Desktop;

/// <summary>
/// The marks of the icon, just outside the four corners of a frame. Rectangles that only move: a path of them is drawn anew for each
/// frame of the screen, and took from 100 to 700 MB more of the graphics card's memory.
/// </summary>
internal sealed class Corners
{
    /// <summary>A level and an upright one for each corner.</summary>
    private readonly (Rectangle Mark, TranslateTransform Place)[] marks = new (Rectangle, TranslateTransform)[8];
    private double thick, across, down;

    /// <param name="ground">Gives them their colour, by a style.</param>
    internal Corners(Canvas ground)
    {
        for (var i = 0; i < marks.Length; i++)
        {
            var place = new TranslateTransform();
            marks[i] = (new() { RenderTransform = place }, place);
            ground.Children.Add(marks[i].Mark);
        }
    }

    /// <param name="across">From a corner to the end of a level mark.</param>
    /// <param name="down">From a corner to the end of an upright one.</param>
    internal void Put(Rect frame, double thick, double across, double down)
    {
        if ((thick, across, down) != (this.thick, this.across, this.down))
        {
            (this.thick, this.across, this.down) = (thick, across, down);
            for (var i = 0; i < marks.Length; i += 2)
            {
                (marks[i].Mark.Width, marks[i].Mark.Height) = (across + thick, thick);
                (marks[i + 1].Mark.Width, marks[i + 1].Mark.Height) = (thick, down + thick);
            }
        }
        for (var i = 0; i < marks.Length; i += 2)
        {
            // Left above, left below, right above, right below
            var (isRight, isBottom) = (i >= 4, i % 4 == 2);
            var x = isRight ? frame.X + frame.Width : frame.X - thick;
            var y = isBottom ? frame.Y + frame.Height : frame.Y - thick;
            (marks[i].Place.X, marks[i].Place.Y) = (isRight ? x - across : x, y);
            (marks[i + 1].Place.X, marks[i + 1].Place.Y) = (x, isBottom ? y - down : y);
        }
    }
}
