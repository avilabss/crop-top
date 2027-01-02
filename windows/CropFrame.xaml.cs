using System.Diagnostics;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.System;

namespace Desktop;

/// <summary>The frame to crop in. Where things are comes from the core; this draws them and passes on hands and keys.</summary>
public sealed partial class CropFrame : UserControl
{
    /// <summary>How far beside a corner or an edge a press still counts as on it. To both sides, that's more than the 40 that Microsoft asks
    /// for where a finger should hit.</summary>
    private const double MouseReach = 14, FingerReach = 28;
    /// <summary>Of the marks around the corners, as on the website.</summary>
    private const double Thick = 5, Long = 28;

    private readonly CropTop core;
    private readonly HashSet<uint> pressed = [];
    private readonly Corners corners;

    /// <summary>The picture, and the same at a half, a quarter and so on: shrunk by more than a half at once, it would flicker.</summary>
    private WriteableBitmap[] levels = [];
    private FrameView view;
    /// <summary>The core has turned the picture already, and this one doesn't have it yet. Drawn before, the old one would lie across.</summary>
    private bool waits;
    /// <summary>Since the last step of a movement.</summary>
    private readonly Stopwatch step = new();

    /// <summary>Hears of another crop, but not of the way there.</summary>
    internal event Action<FrameView>? Moved;

    internal CropFrame(CropTop core, Words words)
    {
        this.core = core;
        view = core.Frame();
        InitializeComponent();
        AutomationProperties.SetName(this, words.Crop);
        AutomationProperties.SetHelpText(this, words.How);
        corners = new(Marks);
    }

    private void TakeRoom(object sender, SizeChangedEventArgs args) => Put(core.SetRoom(args.NewSize.Width, args.NewSize.Height));

    private void StopGliding(object sender, RoutedEventArgs args) => Glide(false);

    /// <summary>Draws nothing until the next picture.</summary>
    internal void Wait()
    {
        waits = true;
        Glide(false);
    }

    internal void Show(WriteableBitmap[] levels)
    {
        this.levels = levels;
        waits = false;
        Put(core.Frame());
        Draw();
    }

    /// <summary>Something else than a hand on it may have moved the frame.</summary>
    internal void Settle() => Put(core.Frame());

    /// <summary>Something was saved.</summary>
    internal void Nod() => Put(core.Nod());

    private void Put(FrameView now)
    {
        Glide(now.Gliding && !waits && IsLoaded);
        if (now == view) return;
        var before = view;
        view = now;
        if (!waits) Draw();
        if (News(before) == News(now)) return;
        if (AutomationPeer.ListenerExists(AutomationEvents.PropertyChanged) && FrameworkElementAutomationPeer.FromElement(this) is { } peer)
        {
            peer.RaisePropertyChangedEvent(ValuePatternIdentifiers.ValueProperty, "", core.CropPlace());
        }
        Moved?.Invoke(now);

        static (uint, uint, uint, uint, double) News(FrameView view) => (view.Width, view.Height, view.Left, view.Top, view.Zoom);
    }

    private bool glides;

    private void Glide(bool should)
    {
        if (glides == should) return;
        glides = should;
        CompositionTarget.Rendering -= Step;
        if (!should) return;
        step.Restart();
        CompositionTarget.Rendering += Step;
    }

    private void Step(object? sender, object args)
    {
        var seconds = step.Elapsed.TotalSeconds;
        step.Restart();
        Put(core.Glide(seconds));
    }

    private void Draw()
    {
        if (levels.Length == 0) return;
        var (picture, inside) = (view.Picture, view.Crop);
        var pixels = picture.Width * (XamlRoot?.RasterizationScale ?? 1);
        var level = Array.FindLast(levels, level => level.PixelWidth >= pixels) ?? levels[0];
        if (Within.Source != level)
        {
            Around.Source = Within.Source = level;
            (Around.Width, Around.Height) = (Within.Width, Within.Height) = (level.PixelWidth, level.PixelHeight);
        }
        (Place.TranslateX, Place.TranslateY) = (picture.X, picture.Y);
        (Place.ScaleX, Place.ScaleY) = (picture.Width / level.PixelWidth, picture.Height / level.PixelHeight);
        Crop.Rect = new(inside.X, inside.Y, inside.Width, inside.Height);
        (Outline.Width, Outline.Height) = (inside.Width, inside.Height);
        Canvas.SetLeft(Outline, inside.X);
        Canvas.SetTop(Outline, inside.Y);
        (Tilt.Angle, Tilt.CenterX, Tilt.CenterY) = (view.Angle, inside.X + inside.Width / 2, inside.Y + inside.Height / 2);
        // On a small frame they don't meet
        corners.Put(inside, Thick, Math.Min(inside.Width / 3, Long), Math.Min(inside.Height / 3, Long));
    }

    private void Press(object sender, PointerRoutedEventArgs args)
    {
        var point = args.GetCurrentPoint(this);
        if (!point.Properties.IsLeftButtonPressed || !CapturePointer(args.Pointer)) return;
        args.Handled = true;
        pressed.Add(point.PointerId);
        Focus(FocusState.Pointer);
        var reach = point.PointerDeviceType == PointerDeviceType.Touch ? FingerReach : MouseReach;
        Put(core.Press(point.PointerId, point.Position.X, point.Position.Y, reach));
    }

    private void Move(object sender, PointerRoutedEventArgs args)
    {
        var point = args.GetCurrentPoint(this);
        // While a button is held, the pointer keeps the look it had
        if (pressed.Contains(point.PointerId)) Put(core.Drag(point.PointerId, point.Position.X, point.Position.Y));
        else ProtectedCursor = InputSystemCursor.Create(Look(point.Position.X, point.Position.Y));
    }

    private InputSystemCursorShape Look(double x, double y) => core.Grip(x, y, MouseReach) switch
    {
        [0, 0] => InputSystemCursorShape.SizeAll,
        [_, 0] => InputSystemCursorShape.SizeWestEast,
        [0, _] => InputSystemCursorShape.SizeNorthSouth,
        [var across, var down] when across == down => InputSystemCursorShape.SizeNorthwestSoutheast,
        _ => InputSystemCursorShape.SizeNortheastSouthwest,
    };

    /// <summary>Also when Windows takes the pointer away, and then a second time.</summary>
    private void Release(object sender, PointerRoutedEventArgs args)
    {
        if (!pressed.Remove(args.Pointer.PointerId)) return;
        Put(core.Release(args.Pointer.PointerId));
        ReleasePointerCapture(args.Pointer);
    }

    private void Wheel(object sender, PointerRoutedEventArgs args)
    {
        args.Handled = true;
        var point = args.GetCurrentPoint(this);
        double turned = point.Properties.MouseWheelDelta;
        // Two fingers put together on a touchpad arrive as a wheel with Ctrl
        var zooms = args.KeyModifiers.HasFlag(VirtualKeyModifiers.Control) || point.PointerDeviceType != PointerDeviceType.Touchpad;
        if (point.Properties.IsHorizontalMouseWheel) Put(core.MoveBy(-turned, 0));
        else if (!zooms) Put(core.MoveBy(0, turned));
        // 20 percent for each notch, which Windows counts as 120
        else Put(core.ZoomAt(point.Position.X, point.Position.Y, Math.Pow(1.2, turned / 120)));
    }

    private void Key(object sender, KeyRoutedEventArgs args)
    {
        var isDown = (VirtualKey key) => InputKeyboardSource.GetKeyStateForCurrentThread(key).HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down);
        if (isDown(VirtualKey.Control) || isDown(VirtualKey.Menu)) return;
        var resize = isDown(VirtualKey.Shift);
        // 10 percent for each press
        var zoom = (double times) => core.ZoomTo(view.Zoom * times);
        FrameView? now = args.Key switch
        {
            VirtualKey.Left => core.Nudge(-1, 0, resize),
            VirtualKey.Right => core.Nudge(1, 0, resize),
            VirtualKey.Up => core.Nudge(0, -1, resize),
            VirtualKey.Down => core.Nudge(0, 1, resize),
            // VK_OEM_PLUS and VK_OEM_MINUS, which C# has no names for: the keys with + and - in any layout
            VirtualKey.Add or (VirtualKey)0xBB => zoom(1.1),
            VirtualKey.Subtract or (VirtualKey)0xBD => zoom(1 / 1.1),
            _ => null,
        };
        if (now == null) return;
        args.Handled = true;
        Put(now);
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new Peer(this);

    /// <summary>For a screen reader: a control whose value is where the crop lies.</summary>
    private sealed partial class Peer(CropFrame frame) : FrameworkElementAutomationPeer(frame), IValueProvider
    {
        public bool IsReadOnly => true;
        public string Value => frame.core.CropPlace();
        public void SetValue(string value) => throw new InvalidOperationException();
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Slider;
        protected override object GetPatternCore(PatternInterface pattern) => pattern == PatternInterface.Value ? this : base.GetPatternCore(pattern);
    }
}
