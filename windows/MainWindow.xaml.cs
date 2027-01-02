using System.Runtime.InteropServices;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.Windows.Storage.Pickers;
using uniffi.say_so;
using Windows.ApplicationModel.DataTransfer;
using Windows.Storage;
using Windows.Storage.Streams;
using Windows.System;
using Windows.UI.ViewManagement;
using Shows = uniffi.crop_top_app.Stage;

namespace Desktop;

/// <summary>The one window: the picture in its frame or the results of several, the settings, and the way to and from other programs.</summary>
public sealed partial class MainWindow : Window
{
    /// <summary>For what other threads want done here. Unlike in the window's DispatcherQueue, a crash in it is noticed.</summary>
    private readonly SynchronizationContext here = SynchronizationContext.Current!;
    private readonly CropTop core;
    private readonly Words words;
    private readonly Offer offer;
    private readonly CropFrame frame;
    private readonly UISettings system = new();
    /// <summary>Not there for up to 3 seconds after two crashes in a row, as reports that wait then go out first.</summary>
    private Reports? reports;
    private State state;
    private uint preview;
    /// <summary>Pictures that wait for the answer about a crash, which one of them may have caused.</summary>
    private Chosen[] waiting = [];
    private bool isClosed;
    /// <summary>Set while the slider only shows what a hand did. It tells of that as of a hand on itself.</summary>
    private bool isShowingZoom;
    /// <summary>What the last notice is about, for "Show": a file, or a folder.</summary>
    private string saved = "";
    /// <summary>Good news goes by itself, as it lies over the picture. Time enough to press "Show".</summary>
    private readonly DispatcherTimer noticeEnds = new() { Interval = TimeSpan.FromSeconds(8) };

    internal MainWindow(Task<SaySo> starting)
    {
        // A third of all for one photo, as the finished picture and other programs need some too
        var memory = (ulong)GC.GetGCMemoryInfo().TotalAvailableMemoryBytes / 3;
        core = new CropTop(App.Results, memory, new Bell(here, () => Show(core!.State())));
        (words, offer, state) = (core.Words(), CropTopAppMethods.Offer(), core.State());
        InitializeComponent();
        frame = new(core, words);
        FramePlace.Child = frame;
        Asked.Begin(core, words, offer);
        core.SetCalm(!system.AnimationsEnabled);
        Marks.Begin(core, WelcomeBlock);
        SetTexts();
        SetWindow();

        Zoom.Maximum = offer.MostZoom;
        // Only now, as its limits already change its value
        Zoom.ValueChanged += ZoomTo;
        frame.Moved += view =>
        {
            isShowingZoom = true;
            Zoom.Value = view.Zoom;
            isShowingZoom = false;
        };
        noticeEnds.Tick += (_, _) =>
        {
            noticeEnds.Stop();
            Notice.IsOpen = false;
        };
        // Out of sight, the opened photo gives its memory back
        VisibilityChanged += (_, args) =>
        {
            isInSight = args.Visible;
            LookAtMarks();
            if (!args.Visible) core.Rest();
        };
        // Somebody came back, which is also when what waits is sent
        Activated += (_, args) =>
        {
            if (args.WindowActivationState == WindowActivationState.Deactivated) return;
            reports?.CameToFront();
            // They may come from there. Windows 10 doesn't tell of a change in all its versions
            core.SetCalm(!system.AnimationsEnabled);
            Marks.Ask();
        };
        AppWindow.Closing += FinishSaving;
        Closed += (_, _) =>
        {
            isClosed = true;
            reports?.Finish();
        };
        Show(state);

        var questions = Task.Run(async () => new Reports(await starting, new Bell(here, ShowReports)));
        // Mostly they are there by now, and waiting for them saves an empty first picture. Nobody notices 0.1 s
        questions.Wait(TimeSpan.FromMilliseconds(100));
        Begin(questions);
        // Once the window is there
        here.Post(_ => HearOfLaterStarts(), null);
    }

    /// <summary>Goes on at once if they are there already.</summary>
    private async void Begin(Task<Reports> questions)
    {
        waiting = [.. Program.Files.Select(ChosenPicture.At)];
        reports = await questions;
        if (isClosed) return;
        Questions.Begin(reports, words);
        reports.CameToFront();
        ShowReports();
        // Once there is nothing else to do, which is after the first picture
        DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, reports.LookForCrash);
    }

    private void SetTexts()
    {
        Title = Bar.Title = App.Name;
        (ChooseText.Text, DropText.Text, PrivateText.Text) = (words.ChoosePictures, words.DropHere, words.Private);
        (TurnText.Text, OthersText.Text, SaveAllButton.Content, CopyLinkButton.Content, ShowFile.Content) =
            (words.Turn, words.OtherPictures, words.SaveAll, words.CopyLink, words.ShowFile);
        (OpenItem.Text, CopyLinkItem.Text, PasteLinkItem.Text, SettingsItem.Text, AboutItem.Text) =
            (words.ChoosePictures, words.CopyLink, words.PasteLink, words.Settings, words.About);
        OpenItem.KeyboardAcceleratorTextOverride = "Ctrl+O";
        AutomationProperties.SetName(Zoom, words.Zoom);
        foreach (var (button, name) in ((Button, string)[])[(MenuButton, words.Menu), (TurnButton, words.Turn), (OthersButton, words.OtherPictures)])
        {
            AutomationProperties.SetName(button, name);
            ToolTipService.SetToolTip(button, name);
        }
    }

    private void SetWindow()
    {
        ExtendsContentIntoTitleBar = true;
        SetTitleBar(Bar);
        AppWindow.TitleBar.PreferredHeightOption = TitleBarHeightOption.Tall;
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "icon.ico"));
        // Windows counts in real pixels here, everything else in ones that grow with the screen's scale
        var scale = GetDpiForWindow(WinRT.Interop.WindowNative.GetWindowHandle(this)) / 96.0;
        // Never larger than what the taskbar leaves free, which is little at a large scale
        var free = DisplayArea.GetFromWindowId(AppWindow.Id, DisplayAreaFallback.Nearest).WorkArea;
        // A photo that lies on its side fits beside the settings
        var (width, height) = (Math.Min((int)(1100 * scale), free.Width), Math.Min((int)(760 * scale), free.Height));
        AppWindow.MoveAndResize(new(free.X + (free.Width - width) / 2, free.Y + (free.Height - height) / 2, width, height));
        if (AppWindow.Presenter is OverlappedPresenter presenter)
        {
            // Four shapes beside each other, and below the picture still some settings and the result
            presenter.PreferredMinimumWidth = Math.Min((int)(380 * scale), free.Width);
            presenter.PreferredMinimumHeight = Math.Min((int)(600 * scale), free.Height);
        }
    }

    /// <summary>The settings beside the picture if there's room for both. In code, as WinUI's size triggers don't work in a Window.</summary>
    private void LayOut(object sender, SizeChangedEventArgs args)
    {
        // Four shapes beside each other with their numbers, and as much again for the picture
        const double Side = 370, Wide = 1.75 * Side;
        // On a low screen with large things on it, a picture half as wide as the settings is better than one without height
        var isLow = args.NewSize.Height < args.NewSize.Width && args.NewSize.Width >= 1.5 * Side;
        var isWide = args.NewSize.Width >= Wide || isLow;
        SideColumn.Width = new(isWide ? Side : 0);
        ChoicesRow.Height = new(isWide ? 0 : 4, GridUnitType.Star);
        Grid.SetRowSpan(PictureSide, isWide ? 3 : 1);
        PictureSide.Margin = isWide ? new(16, 4, 0, 16) : new(16, 4, 16, 8);
        Grid.SetRow(Choices, isWide ? 0 : 1);
        Grid.SetRowSpan(Choices, isWide ? 2 : 1);
        Grid.SetColumn(Choices, isWide ? 1 : 0);
        Grid.SetColumn(ResultBar, isWide ? 1 : 0);
        // Else they would leave the zoom less than 200 or so
        TurnText.Visibility = OthersText.Visibility = Texts.If(args.NewSize.Width - SideColumn.Width.Value >= 480);
        // Long warnings scroll, and leave the settings some room
        OneScroll.MaxHeight = args.NewSize.Height / 3;
    }

    // What it shows

    private async void Show(State now)
    {
        // There may be something new just as the window closes, and touching that would throw
        if (isClosed) return;
        var before = state;
        state = now;
        var (isOne, isMany) = (now.Stage == Shows.One, now.Stage == Shows.Many);
        Welcome.Visibility = Texts.If(!isOne && !isMany);
        LookAtMarks();
        FramePlace.Visibility = FrameTools.Visibility = Texts.If(isOne);
        Several.Visibility = Texts.If(isMany);
        Controls.Visibility = Texts.If(isOne || isMany);
        WorkingText.Text = now.Working;
        Working.Visibility = Texts.If(now.Working != "");
        Asked.Show(now.Settings, now.Partly);

        One.Show(isMany ? [] : now.Results, now.Outdated, outcome => new(core, words, this, outcome, isOneOfMany: false));
        Many.Show(isMany ? now.Results : [], now.Outdated, outcome => new(core, words, this, outcome, isOneOfMany: true));
        var hasAll = isMany && now.Results.Any(result => result.IsDone);
        SaveAllButton.Visibility = Texts.If(hasAll);
        SaveAllButton.IsEnabled = now.IsReady;
        OneScroll.Visibility = Texts.If(!isMany);
        ResultBar.Visibility = Texts.If(hasAll || !isMany && now.Results.Length > 0);
        // "Saved" is about something that isn't there any more
        if (now.Outdated && Notice.Severity == InfoBarSeverity.Success) Notice.IsOpen = false;
        if (now.IsReady && now.Results is [var one] && one.Id != before.Results.FirstOrDefault()?.Id) ReadOut(one);

        if (now.Preview != preview)
        {
            preview = now.Preview;
            frame.Wait();
            var picture = await Task.Run(core.Preview);
            if (picture != null && await Bitmaps.Levels(picture) is var levels && preview == now.Preview) frame.Show(levels);
        }
        else frame.Settle();
    }

    /// <summary>Kept, as the window can't be asked for it any more while it closes.</summary>
    private bool isInSight;

    private void LookAtMarks()
    {
        Marks.IsSeen = isInSight && Welcome.Visibility == Visibility.Visible && Work.Visibility == Visibility.Visible;
        Marks.Ask();
    }

    /// <summary>Two reasons to close the marks, of which one can end before the other.</summary>
    private bool isMouseOver, isPictureOver;

    private void HoldMarks() => Marks.IsHeld = isMouseOver || isPictureOver;

    private void SeeMouse(object sender, PointerRoutedEventArgs args)
    {
        isMouseOver = true;
        HoldMarks();
    }

    private void LoseMouse(object sender, PointerRoutedEventArgs args)
    {
        isMouseOver = false;
        HoldMarks();
    }

    /// <summary>The one result there is, for the keyboard.</summary>
    private Outcome? Result => !state.Outdated && state.Stage != Shows.Many ? state.Results.FirstOrDefault(result => result.IsDone) : null;

    /// <summary>To who can't see that it's there.</summary>
    private void ReadOut(Outcome result) => ReadOut(string.Join(" ", [result.Facts, result.Meets, .. result.Warnings]));

    private void ReadOut(string text) => FrameworkElementAutomationPeer.CreatePeerForElement(frame).RaiseNotificationEvent(
        AutomationNotificationKind.ActionCompleted, AutomationNotificationProcessing.MostRecent, text, "result");

    private void ShowReports()
    {
        if (isClosed || reports?.State() is not { } now) return;
        Questions.Show(now);
        // Else the Tab key would reach what lies below
        Work.Visibility = Texts.If(now.Page == null);
        LookAtMarks();
        MenuButton.IsEnabled = now.Page == null;
        if (now.AsksFirst) return;
        core.Choose(waiting);
        waiting = [];
    }

    /// <param name="path">What was saved, to be shown where it lies.</param>
    private void Say(string text, bool isGood, string path = "")
    {
        if (isClosed) return;
        (Notice.Message, Notice.Severity, saved) = (text, isGood ? InfoBarSeverity.Success : InfoBarSeverity.Warning, path);
        ShowFile.Visibility = Texts.If(path != "");
        Notice.IsOpen = true;
        noticeEnds.Stop();
        if (isGood) noticeEnds.Start();
    }

    /// <summary>Something that needs other programs or parts of Windows. If those fail, that is said, and the app goes on.</summary>
    internal async Task Attempt(string problem, Func<Task> act)
    {
        try
        {
            await act();
        }
        catch (Exception e) when (Trouble.IsFromOutside(e))
        {
            Say(problem, isGood: false);
        }
    }

    private async void ShowSaved(object sender, RoutedEventArgs args)
    {
        if (Directory.Exists(saved))
        {
            await Launcher.LaunchFolderPathAsync(saved);
            return;
        }
        var options = new FolderLauncherOptions();
        try
        {
            options.ItemsToSelect.Add(await StorageFile.GetFileFromPathAsync(saved));
        }
        catch (Exception e) when (Trouble.IsFromOutside(e))
        {
            // Somebody moved it meanwhile. The folder is still of use, if it's there
        }
        await Launcher.LaunchFolderPathAsync(Path.GetDirectoryName(saved), options);
    }

    // Taking pictures

    /// <summary>Counts what was asked for, as a picture from another program can take long to come.</summary>
    private int takes;

    private void Take(params Chosen[] all)
    {
        if (all.Length == 0 || isClosed) return;
        takes++;
        if (reports?.State().AsksFirst != false) waiting = all;
        else core.Choose(all);
    }

    private async void HearOfLaterStarts()
    {
        await foreach (var (files, when) in Program.LaterStarts.ReadAllAsync()) ComeBackWith(files, when);
    }

    /// <summary>Another start of the program, with "Open with" for instance.</summary>
    private void ComeBackWith(string[] files, DateTime when)
    {
        if (isClosed) return;
        if (AppWindow.Presenter is OverlappedPresenter { State: OverlappedPresenterState.Minimized } presenter) presenter.Restore();
        Activate();
        SetForegroundWindow(WinRT.Interop.WindowNative.GetWindowHandle(this));
        // Several that are opened together in Explorer come as so many starts, one right after the other. Nobody opens two by hand
        // within a second
        var isMore = when - lastFiles < TimeSpan.FromSeconds(1);
        if (files.Length == 0) return;
        together = isMore ? [.. together, .. files] : files;
        lastFiles = when;
        Take([.. together.Select(ChosenPicture.At)]);
    }

    private string[] together = Program.Files;
    private DateTime lastFiles = Program.Files.Length > 0 ? Program.Started : DateTime.MinValue;

    private async void Open(object sender, RoutedEventArgs args)
    {
        var dialog = new FileOpenPicker(AppWindow.Id) { SuggestedStartLocation = PickerLocationId.PicturesLibrary, ViewMode = PickerViewMode.Thumbnail };
        foreach (var ending in App.Endings) dialog.FileTypeFilter.Add(ending);
        // Windows may be able to read others, such as the raw files of cameras
        dialog.FileTypeFilter.Add("*");
        var files = await dialog.PickMultipleFilesAsync();
        Take([.. files.Select(file => ChosenPicture.At(file.Path))]);
    }

    /// <summary>While a result is dragged out. Let go too early, it would take the place of the picture it's from.</summary>
    internal bool IsGivingAway { private get; set; }

    private void AcceptPictures(object sender, DragEventArgs args)
    {
        if (Questions.Visibility == Visibility.Visible || IsGivingAway) return;
        if (!args.DataView.Contains(StandardDataFormats.StorageItems) && !args.DataView.Contains(StandardDataFormats.Bitmap)) return;
        args.AcceptedOperation = DataPackageOperation.Copy;
        DropMark.Visibility = Visibility.Visible;
        isPictureOver = true;
        HoldMarks();
    }

    private void ForgetDrop(object sender, DragEventArgs args)
    {
        DropMark.Visibility = Visibility.Collapsed;
        isPictureOver = false;
        HoldMarks();
    }

    private async void TakeDropped(object sender, DragEventArgs args)
    {
        ForgetDrop(sender, args);
        // The other program has to stay until all is read
        var waits = args.GetDeferral();
        await Attempt(CantReadPasted, () => TakeFrom(args.DataView));
        waits.Complete();
    }

    private string CantReadPasted => words.CantRead.Replace("{name}", words.Pasted);

    /// <summary>Files, or a picture that isn't one, such as a copied part of the screen. Not if something else was opened before it came.
    /// False if there's neither.</summary>
    private async Task<bool> TakeFrom(DataPackageView data)
    {
        var mine = ++takes;
        if (data.Contains(StandardDataFormats.StorageItems))
        {
            var files = (await data.GetStorageItemsAsync()).OfType<StorageFile>();
            if (mine == takes) Take([.. files.Select(ChosenPicture.Of)]);
            return true;
        }
        // Many programs put a PNG beside the bitmap, which alone keeps what is see-through
        IRandomAccessStream? picture = null;
        if (data.Contains("PNG")) picture = await data.GetDataAsync("PNG") as IRandomAccessStream;
        if (picture == null && data.Contains(StandardDataFormats.Bitmap)) picture = await (await data.GetBitmapAsync()).OpenReadAsync();
        if (picture == null) return false;
        if (mine == takes) Take(new ChosenPicture(words.Pasted, null, () => Task.FromResult(picture.CloneStream())));
        return true;
    }

    private async void Paste() => await Attempt(CantReadPasted, async () =>
    {
        if (!await TakeFrom(Clipboard.GetContent())) UseCopiedLink();
    });

    private void PasteLink(object sender, RoutedEventArgs args) => UseCopiedLink();

    /// <summary>Counts what was asked for, as texts can be slow too.</summary>
    private int links;

    private async void UseCopiedLink()
    {
        var mine = ++links;
        var text = "";
        try
        {
            var data = Clipboard.GetContent();
            if (data.Contains(StandardDataFormats.Text)) text = await data.GetTextAsync();
        }
        catch (Exception e) when (Trouble.IsFromOutside(e))
        {
            // Then there is no link to use, and that is said
        }
        if (mine == links && !core.OpenLink(text)) Say(words.NoLink, isGood: false);
    }

    private void CopyLink(object sender, RoutedEventArgs args)
    {
        copies++;
        var link = core.Link();
        if (Clips.Put(data => data.SetText(link))) Say(words.LinkCopied, isGood: true);
    }

    // Giving results

    internal async void Save(Outcome result)
    {
        var ending = Path.GetExtension(result.Name);
        var dialog = new FileSavePicker(AppWindow.Id)
        {
            SuggestedStartLocation = PickerLocationId.PicturesLibrary,
            SuggestedFileName = Path.GetFileNameWithoutExtension(result.Name),
            DefaultFileExtension = ending,
        };
        var format = offer.Formats.First(format => "." + format.Ending == ending);
        dialog.FileTypeChoices.Add(format.Name, [ending]);
        // Nothing comes back when it was closed
        if (await dialog.PickSaveFileAsync() is not { Path: var path }) return;
        await Try(() => core.Save(result.Id, path), () =>
        {
            // Unless something else is there by now
            if (Result?.Id == result.Id) frame.Nod();
            return (words.Saved, path);
        });
    }

    private async void SaveAll(object sender, RoutedEventArgs args)
    {
        // Those on the screen now. While a folder is chosen, others can arrive
        var ids = state.Results.Where(result => result.IsDone).Select(result => result.Id).ToArray();
        var dialog = new FolderPicker(AppWindow.Id) { SuggestedStartLocation = PickerLocationId.PicturesLibrary };
        if (await dialog.PickSingleFolderAsync() is not { Path: var folder }) return;
        await Try(() => core.SaveAll(ids, folder), () => (words.SavedAll.Replace("{count}", ids.Length.ToString()), folder));
    }

    /// <summary>How many are being written.</summary>
    private int saves;

    /// <summary>A file that is being written is finished first, out of sight.</summary>
    private void FinishSaving(AppWindow sender, AppWindowClosingEventArgs args)
    {
        if (saves == 0) return;
        args.Cancel = true;
        sender.Hide();
    }

    /// <summary>Until the last one has returned, the app doesn't end: closing the window only hides it.</summary>
    /// <param name="done">What to say, and the path to show.</param>
    private async Task Try(Action save, Func<(string, string)> done)
    {
        saves++;
        try
        {
            await Task.Run(save);
            var (text, path) = done();
            Say(text, isGood: true, path);
        }
        catch (NotSaved problem)
        {
            Say(core.WhyNotSaved(problem), isGood: false);
            // Closed meanwhile, it comes back to say so
            if (!AppWindow.IsVisible) AppWindow.Show();
        }
        finally
        {
            saves--;
            if (saves == 0 && !AppWindow.IsVisible) Close();
        }
    }

    /// <summary>For another program, which may read it for a day.</summary>
    internal async Task<StorageFile> HandOut(Outcome result) =>
        await StorageFile.GetFileFromPathAsync(core.HandOut(result.Id) ?? throw new FileNotFoundException());

    internal string Failed(Outcome result) => words.Failed.Replace("{name}", result.Name);

    internal async void Share(Outcome result) => await Attempt(Failed(result), async () =>
    {
        var file = await HandOut(result);
        var window = WinRT.Interop.WindowNative.GetWindowHandle(this);
        if (sharing == null)
        {
            sharing = DataTransferManagerInterop.GetForWindow(window);
            sharing.DataRequested += (_, asked) =>
            {
                asked.Request.Data.Properties.Title = shared!.Name;
                asked.Request.Data.SetStorageItems(new[] { shared });
            };
        }
        shared = file;
        DataTransferManagerInterop.ShowShareUIForWindow(window);
    });

    /// <summary>Asks for the file as soon as Windows shows whom to share it with.</summary>
    private DataTransferManager? sharing;
    private StorageFile? shared;

    /// <summary>Counts what was asked for, as a large picture takes a moment, and something else may be copied meanwhile.</summary>
    private int copies;

    /// <summary>For other programs: the pixels for a text or a drawing, and the file itself for a folder or a mail.</summary>
    internal async void Copy(Outcome result) => await Attempt(Failed(result), async () =>
    {
        var mine = ++copies;
        var file = await HandOut(result);
        var pixels = await Task.Run(() => core.Picture(result.Id, uint.MaxValue));
        if (pixels == null) return;
        var png = await Bitmaps.Png(pixels);
        if (mine != copies) return;
        var isCopied = Clips.Put(data =>
        {
            data.SetStorageItems(new[] { file });
            data.SetBitmap(RandomAccessStreamReference.CreateFromStream(png));
            data.SetData("PNG", png);
        });
        if (isCopied) Say(words.PictureCopied, isGood: true);
    });

    internal async void LookAt(Outcome result)
    {
        var (room, scale) = (Content.XamlRoot.Size, Content.XamlRoot.RasterizationScale);
        // What the dialog leaves around it: its margin, title and button
        var (width, height) = (Math.Max(200, room.Width - 100), Math.Max(100, room.Height - 220));
        var pixels = await Task.Run(() => core.Picture(result.Id, (uint)(Math.Max(width, height) * scale)));
        if (pixels == null) return;
        var bitmap = await Bitmaps.Of(pixels);
        var picture = new Image { Source = bitmap, Width = bitmap.PixelWidth / scale, Height = bitmap.PixelHeight / scale };
        AutomationProperties.SetName(picture, result.Name);
        await Ask(words.Look, new Viewbox { Child = picture, StretchDirection = StretchDirection.DownOnly, MaxWidth = width, MaxHeight = height }, words.Close);
    }

    // The rest

    private async void ShowAbout(object sender, RoutedEventArgs args)
    {
        var (site, source, licences) = (Link(App.Site.Replace("https://", "")), Link(words.Source), Link(words.Licences));
        (site.NavigateUri, source.NavigateUri) = (new(App.Site), new(App.Source));
        licences.Click += async (_, _) => await Launcher.LaunchFileAsync(await StorageFile.GetFileFromPathAsync(Path.Combine(AppContext.BaseDirectory, "licences.txt")));
        await Ask(words.About, new StackPanel
        {
            Children =
            {
                Line($"{App.Name} {App.Version}"),
                Line(words.Private),
                site,
                source,
                licences,
                Line(words.Credit),
            },
        }, words.Close);

        // Without their usual room at the sides, to stand in line with the texts
        static HyperlinkButton Link(string text) => new() { Content = text, Padding = new(0, 4, 0, 4) };
        static TextBlock Line(string text) => new() { Text = text, TextWrapping = TextWrapping.Wrap, Margin = new(0, 0, 0, 8) };
    }

    private bool isAsking;

    private async Task Ask(string title, UIElement content, string close)
    {
        // A double click asks twice, and a second dialog at once would end the app
        if (isAsking || isClosed) return;
        isAsking = true;
        var dialog = new ContentDialog { XamlRoot = Content.XamlRoot, Title = title, Content = content, CloseButtonText = close };
        // Windows' own limit is for texts. This is more than any screen has
        dialog.Resources["ContentDialogMaxWidth"] = dialog.Resources["ContentDialogMaxHeight"] = 10_000.0;
        await dialog.ShowAsync();
        isAsking = false;
    }

    private void OpenSettings(object sender, RoutedEventArgs args) => reports?.OpenSettings();

    private void Turn(object sender, RoutedEventArgs args) => Turn();

    private void Turn()
    {
        if (state.Stage != Shows.One) return;
        core.Turn();
        // At once, as a movement of the mouse would draw the new frame around the old picture
        Show(core.State());
    }

    private void ZoomTo(object sender, Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs args)
    {
        if (isShowingZoom) return;
        core.ZoomTo(args.NewValue);
        frame.Settle();
    }

    private void OpenByKey(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args) => ByKey(args, () => Open(sender, new()));

    private void SaveByKey(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args) => ByKey(args, () =>
    {
        if (Result is { } result) Save(result);
        else if (SaveAllButton is { Visibility: Visibility.Visible, IsEnabled: true }) SaveAll(sender, new());
    });

    private void TurnByKey(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args) => ByKey(args, Turn);

    private void CopyByKey(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args) => ByKey(args, () =>
    {
        if (Result is { } result) Copy(result);
    }, isForTexts: true);

    private void PasteByKey(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args) => ByKey(args, Paste, isForTexts: true);

    /// <param name="isForTexts">In a field, the key keeps its usual meaning.</param>
    private void ByKey(KeyboardAcceleratorInvokedEventArgs args, Action act, bool isForTexts = false)
    {
        if (Questions.Visibility == Visibility.Visible || isForTexts && FocusManager.GetFocusedElement(Content.XamlRoot) is TextBox) return;
        args.Handled = true;
        act();
    }

    [LibraryImport("user32.dll")]
    private static partial uint GetDpiForWindow(nint window);

    [LibraryImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool SetForegroundWindow(nint window);
}

/// <summary>Has something done on the window's thread after a change in the core, once for many changes.</summary>
internal sealed partial class Bell(SynchronizationContext window, Action act) : Listener
{
    private int isRung;

    public void Changed()
    {
        if (Interlocked.Exchange(ref isRung, 1) == 1) return;
        window.Post(_ =>
        {
            Interlocked.Exchange(ref isRung, 0);
            act();
        }, null);
    }
}
