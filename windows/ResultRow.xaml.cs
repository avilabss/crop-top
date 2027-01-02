using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.ApplicationModel.DataTransfer;

namespace Desktop;

/// <summary>What became of one picture.</summary>
public sealed partial class ResultRow : UserControl
{
    private readonly CropTop core;
    private readonly MainWindow window;

    internal Outcome Outcome { get; }

    /// <param name="isOneOfMany">Each then has its name, and "Save all" is the button that stands out.</param>
    internal ResultRow(CropTop core, Words words, MainWindow window, Outcome outcome, bool isOneOfMany)
    {
        (this.core, this.window, Outcome) = (core, window, outcome);
        InitializeComponent();
        foreach (var warning in outcome.Warnings) Remark(warning, "Warning");
        foreach (var note in outcome.Notes) Remark(note, "Small");
        if (!outcome.IsDone) return;

        Done.Visibility = Visibility.Visible;
        FileName.Tell(isOneOfMany ? outcome.Name : "");
        Facts.Text = outcome.Facts;
        Meets.Tell(outcome.Meets);
        SaveButton.Content = words.Save;
        if (!isOneOfMany) SaveButton.Style = (Style)Application.Current.Resources["AccentButtonStyle"];
        foreach (var (button, name) in ((Button, string)[])[(LookButton, words.Look), (ShareButton, words.Share), (CopyButton, words.CopyPicture)])
        {
            ToolTipService.SetToolTip(button, name);
            AutomationProperties.SetName(button, name);
        }
        // For a screen reader, with several the same buttons are there many times
        if (isOneOfMany) foreach (var button in (Button[])[LookButton, SaveButton, ShareButton, CopyButton]) AutomationProperties.SetHelpText(button, outcome.Name);
        Loaded += ShowThumbnail;
        // A button tells of a press only who insists
        LookButton.AddHandler(PointerPressedEvent, new PointerEventHandler((_, args) => pressed = args.GetCurrentPoint(LookButton)), handledEventsToo: true);
    }

    private PointerPoint? pressed;

    /// <summary>It no longer belongs to what's asked for.</summary>
    internal bool IsOutdated
    {
        set => (Opacity, Done.IsHitTestVisible, LookButton.IsEnabled, SaveButton.IsEnabled, ShareButton.IsEnabled, CopyButton.IsEnabled) =
            (value ? 0.5 : 1, !value, !value, !value, !value, !value);
    }

    private void Remark(string text, string style) =>
        Remarks.Children.Add(new TextBlock { Text = text, Style = (Style)Application.Current.Resources[style], Visibility = Visibility.Visible });

    private async void ShowThumbnail(object sender, RoutedEventArgs args)
    {
        Loaded -= ShowThumbnail;
        var side = (uint)Math.Ceiling(LookButton.Width * XamlRoot.RasterizationScale);
        // Gone if something else is asked for by now
        if (await Task.Run(() => core.Picture(Outcome.Id, side)) is { } pixels) Thumbnail.Source = await Bitmaps.Of(pixels);
    }

    private void SaveIt(object sender, RoutedEventArgs args) => window.Save(Outcome);

    private void ShareIt(object sender, RoutedEventArgs args) => window.Share(Outcome);

    private void CopyIt(object sender, RoutedEventArgs args) => window.Copy(Outcome);

    private void LookAt(object sender, RoutedEventArgs args) => window.LookAt(Outcome);

    /// <summary>CanDrag does nothing on a button, which keeps the mouse to itself.</summary>
    private async void DragAway(object sender, PointerRoutedEventArgs args)
    {
        var now = args.GetCurrentPoint(LookButton);
        // By as much as Windows itself takes for the start of a drag (SM_CXDRAG)
        const double Far = 4;
        if (pressed is not { } from || !now.IsInContact || Math.Abs(now.Position.X - from.Position.X) + Math.Abs(now.Position.Y - from.Position.Y) < Far) return;
        pressed = null;
        window.IsGivingAway = true;
        // Throws if DragOut cancels it
        await window.Attempt(window.Failed(Outcome), async () => await LookButton.StartDragAsync(now));
        window.IsGivingAway = false;
    }

    private async void DragOut(UIElement sender, DragStartingEventArgs args)
    {
        var waits = args.GetDeferral();
        try
        {
            args.Data.RequestedOperation = DataPackageOperation.Copy;
            args.AllowedOperations = DataPackageOperation.Copy;
            args.Data.SetStorageItems(new[] { await window.HandOut(Outcome) });
        }
        catch (Exception e) when (Trouble.IsFromOutside(e))
        {
            args.Cancel = true;
        }
        finally
        {
            waits.Complete();
        }
    }
}
