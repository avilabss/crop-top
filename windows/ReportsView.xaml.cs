using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using uniffi.say_so;
using Windows.System;

namespace Desktop;

/// <summary>Whether a crash report may be sent, the choice for later ones, and a problem in somebody's own words.</summary>
public sealed partial class ReportsView : UserControl
{
    private static readonly Reporting[] All = [Reporting.Ask, Reporting.Always, Reporting.Never];

    private Words words = null!;
    private Reports reports = null!;
    private ReportsPage? page;
    /// <summary>The choice as it's shown, to tell a new one from that. The control says both in the same way.</summary>
    private Reporting shown;

    public ReportsView() => InitializeComponent();

    internal void Begin(Reports reports, Words words)
    {
        (this.reports, this.words) = (reports, words);
        (AfterACrash.Text, ReportText.Text, TooLong.Text, WhyAsked.Text) = (words.AfterACrash, words.ReportText, words.TooLong, words.WhyAsked);
        foreach (var name in (string[])[words.Ask, words.Always, words.Never]) Choices.Items.Add(name);
        AutomationProperties.SetName(Choices, words.AfterACrash);
        (Always.Content, Write.Content, WholeReport.Text) = (words.AlwaysFromNowOn, words.Write, words.WholeReport);
    }

    internal void Show(ReportsState state)
    {
        NotKept.Tell(state.NotSaved ? $"{words.NotKept}. {words.NotKeptText}" : "");
        var isNew = page != state.Page;
        page = state.Page;
        shown = state.Reporting;
        Choices.SelectedIndex = Array.IndexOf(All, shown);
        if (!isNew) return;
        Visibility = Texts.If(page != null);
        if (page == null) return;

        Choice.Visibility = Texts.If(page is ReportsPage.Settings);
        Writing.Visibility = Texts.If(page is ReportsPage.Crash or ReportsPage.Problem);
        Sent.Visibility = Texts.If(page is ReportsPage.Sent);
        Report.Visibility = Texts.If(page is ReportsPage.Crash or ReportsPage.CheckProblem);
        // Where the keyboard begins. Enter pressed there twice sends nothing
        Control first = page switch
        {
            ReportsPage.Settings => ShowPage(words.Settings, "", words.Done, words.ReportAProblem, Back),
            ReportsPage.Crash(var report) => ShowCrash(report, state.Reporting),
            ReportsPage.Problem(var text) => ShowProblem(text),
            ReportsPage.CheckProblem(var report) => ShowCheck(report),
            ReportsPage.Sent(var number, _, _) => ShowSent(number),
            _ => ShowPage(words.TooLate, words.TooLateText, words.Done, null, Back),
        };
        Scroll.ChangeView(null, 0, null, disableAnimation: true);
        // Only what is laid out takes the keyboard
        UpdateLayout();
        first.Focus(FocusState.Programmatic);
    }

    private Control ShowPage(string heading, string text, string back, string? next, Control first)
    {
        Heading.Text = heading;
        Text.Tell(text);
        (Back.Content, Next.Content, Next.Visibility, Next.IsEnabled) = (back, next, Texts.If(next != null), true);
        return first;
    }

    private Control ShowCrash(string report, Reporting reporting)
    {
        Ask(words.Note, "", words.NoteText, lines: 1);
        Always.IsChecked = false;
        Always.Visibility = Texts.If(reporting != Reporting.Always);
        WhyAsked.Visibility = Texts.If(reporting == Reporting.Always);
        Whole.Text = report;
        return ShowPage(words.CrashTitle, words.CrashText, words.DontSend, words.Send, Note);
    }

    private Control ShowProblem(string text)
    {
        ShowPage(words.ReportAProblem, "", words.Back, words.Next, Note);
        // Several, to say that more than one is welcome
        Ask(words.ProblemQuestion, text, words.ProblemText, lines: 5);
        Always.Visibility = WhyAsked.Visibility = Visibility.Collapsed;
        return Note;
    }

    private Control ShowCheck(string report)
    {
        Whole.Text = report;
        ShowPage(words.CheckTitle, "", words.Back, words.Send, Back);
        LetSendSoon();
        return Back;
    }

    /// <summary>"Send" is where "Next" was, and a double click there would send a report unseen.</summary>
    private async void LetSendSoon()
    {
        Next.IsEnabled = false;
        await Task.Delay(500); // The slowest double click Windows takes for one, unless somebody chose otherwise
        Next.IsEnabled = true;
    }

    private Control ShowSent(string number)
    {
        Number.Text = number;
        Copy.Content = words.Copy;
        NoMail.Tell("");
        return ShowPage(words.Thanks, words.ThanksText, words.Done, null, Copy);
    }

    private void Ask(string label, string text, string below, int lines)
    {
        // Each about 20 high, and what is around them
        (Note.Header, Note.AcceptsReturn, Note.MinHeight, Note.MaxHeight) = (label, lines > 1, 20 * lines + 12, 240);
        Note.Text = text;
        NoteText.Text = below;
        LookAtNote();
    }

    private void LookAtNote(object sender, TextChangedEventArgs args) => LookAtNote();

    private void LookAtNote()
    {
        TooLong.Tell(reports.IsTooLong(Note.Text) ? words.TooLong : "");
        if (page is ReportsPage.Problem) Next.IsEnabled = !string.IsNullOrWhiteSpace(Note.Text);
    }

    private void SetReporting(object sender, SelectionChangedEventArgs args)
    {
        if (Choices.SelectedIndex < 0 || All[Choices.SelectedIndex] == shown) return;
        shown = All[Choices.SelectedIndex];
        reports.SetReporting(shown);
    }

    private void Close(object sender, RoutedEventArgs args) => reports.ClosePage();

    private void CloseWithEscape(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = page != null;
        if (args.Handled) reports.ClosePage();
    }

    private void GoOn(object sender, RoutedEventArgs args)
    {
        switch (page)
        {
            case ReportsPage.Settings: reports.ReportProblem(); break;
            case ReportsPage.Crash: reports.SendCrash(Note.Text, Always.IsChecked == true); break;
            case ReportsPage.Problem: reports.CheckProblem(Note.Text); break;
            case ReportsPage.CheckProblem: reports.SendProblem(); break;
        }
    }

    private async void WriteMail(object sender, RoutedEventArgs args)
    {
        if (page is ReportsPage.Sent(_, var mail, _)) NoMail.Tell(await Launcher.LaunchUriAsync(new(mail)) ? "" : words.NoMail);
    }

    private void CopyNumber(object sender, RoutedEventArgs args)
    {
        if (page is ReportsPage.Sent(_, _, var toCopy) && Clips.Put(data => data.SetText(toCopy))) Copy.Content = words.Copied;
    }
}
