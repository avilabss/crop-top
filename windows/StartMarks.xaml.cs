using System.Diagnostics;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Desktop;

/// <summary>The corners on the start screen, which try a few shapes. The core says where they are and when to ask again.</summary>
public sealed partial class StartMarks : UserControl
{
    /// <summary>Since the core was asked last. Stands at 0 before the first time, and while nobody sees them.</summary>
    private readonly Stopwatch step = new();
    /// <summary>Between two shapes, when there is nothing to draw.</summary>
    private readonly DispatcherTimer rest = new();
    private readonly Corners corners;
    private CropTop? core;
    private FrameworkElement inside = null!;

    public StartMarks()
    {
        InitializeComponent();
        corners = new(Marks);
        rest.Tick += (_, _) => Ask();
    }

    /// <summary>A picture or the mouse is over them.</summary>
    internal bool IsHeld
    {
        get;
        set
        {
            if (field == value) return;
            field = value;
            Ask();
        }
    }

    /// <summary>Otherwise they neither move nor wait for their next shape.</summary>
    internal bool IsSeen { get; set; }

    /// <param name="inside">What lies in the middle, and has to stay free.</param>
    internal void Begin(CropTop core, FrameworkElement inside)
    {
        (this.core, this.inside) = (core, inside);
        inside.SizeChanged += (_, _) => Ask();
    }

    private void FollowSize(object sender, SizeChangedEventArgs args) => Ask();

    /// <summary>Also as soon as something changes that they go by.</summary>
    internal void Ask()
    {
        rest.Stop();
        if (!IsSeen || core == null || ActualWidth == 0 || inside.ActualWidth == 0)
        {
            Move(false);
            step.Reset();
            return;
        }
        // Before a window is first drawn it's laid out more than once, and each new size would end how they open. So they begin with a frame
        if (!step.IsRunning)
        {
            Move(true);
            return;
        }
        var now = core.Marks(step.Elapsed.TotalSeconds, ActualWidth, ActualHeight, inside.ActualWidth, inside.ActualHeight, IsHeld);
        step.Restart();
        // 4 as on the website. Without a length there is no room for them, and nothing to draw
        corners.Put(now.Place, thick: now.Long > 0 ? 4 : 0, now.Long, now.Long);
        Move(now.Wait == 0);
        if (now.Wait is not > 0) return;
        rest.Interval = TimeSpan.FromSeconds(now.Wait.Value);
        rest.Start();
    }

    private bool moves;

    private void Move(bool should)
    {
        if (moves == should) return;
        moves = should;
        if (should) CompositionTarget.Rendering += Step;
        else CompositionTarget.Rendering -= Step;
    }

    private void Step(object? sender, object args)
    {
        step.Start();
        Ask();
    }
}
