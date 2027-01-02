using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;

namespace Desktop;

internal static class Texts
{
    /// <summary>Takes no room while there is nothing to say. A screen reader hears of a change if the text has a LiveSetting.</summary>
    internal static void Tell(this TextBlock block, string? text)
    {
        text ??= "";
        if (block.Text == text) return;
        block.Text = text;
        block.Visibility = If(text != "");
        if (text != "") FrameworkElementAutomationPeer.FromElement(block)?.RaiseAutomationEvent(AutomationEvents.LiveRegionChanged);
    }

    internal static Visibility If(bool shown) => shown ? Visibility.Visible : Visibility.Collapsed;
}
