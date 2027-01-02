using System.Runtime.InteropServices;
using System.Threading.Channels;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.Windows.AppLifecycle;
using Windows.ApplicationModel.Activation;

namespace Desktop;

internal static partial class Program
{
    /// <summary>Pictures to start with, from "Open with".</summary>
    internal static string[] Files { get; private set; } = [];

    internal static DateTime Started { get; private set; }

    /// <summary>The same for each later start, and when it came. They wait here for the window, as Explorer starts one for each picture at
    /// the same time.</summary>
    internal static ChannelReader<(string[] Files, DateTime When)> LaterStarts => later.Reader;
    private static readonly Channel<(string[], DateTime)> later = Channel.CreateUnbounded<(string[], DateTime)>();

    [STAThread]
    private static void Main(string[] files)
    {
        WinRT.ComWrappersSupport.InitializeComWrappers();
        // Before others can find this one, or Windows would drop what they send
        AppInstance.GetCurrent().Activated += (_, start) => later.Writer.TryWrite((FilesOf(start), DateTime.UtcNow));
        // One window is enough, and the first one gets this one's pictures. A copy of the program in another folder counts as another
        var first = AppInstance.FindOrRegisterForKey("main");
        if (!first.IsCurrent)
        {
            var start = AppInstance.GetCurrent().GetActivatedEventArgs();
            // Windows lets only the program that somebody just started bring a window to the front
            AllowSetForegroundWindow(first.ProcessId);
            // On another thread, because this one can't answer Windows while it waits
            Task.Run(() => first.RedirectActivationToAsync(start).AsTask()).Wait();
            return;
        }
        (Files, Started) = (files, DateTime.UtcNow);
        // The uninstaller looks for this, and asks to close the app
        using var running = new Mutex(false, App.Id);
        Application.Start(_ =>
        {
            SynchronizationContext.SetSynchronizationContext(new DispatcherQueueSynchronizationContext(DispatcherQueue.GetForCurrentThread()));
            new App();
        });
    }

    /// <summary>The pictures another start of the program was given. They come as one line, as it was typed.</summary>
    private static unsafe string[] FilesOf(AppActivationArguments start)
    {
        if (start.Data is not ILaunchActivatedEventArgs { Arguments: { Length: > 0 } line }) return [];
        var words = CommandLineToArgv(line, out var count);
        try
        {
            // The program's own name comes first
            return [.. Enumerable.Range(1, Math.Max(0, count - 1)).Select(i => Marshal.PtrToStringUni(((nint*)words)[i])!)];
        }
        finally
        {
            Marshal.FreeHGlobal(words);
        }
    }

    [LibraryImport("shell32.dll", EntryPoint = "CommandLineToArgvW", StringMarshalling = StringMarshalling.Utf16)]
    private static partial nint CommandLineToArgv(string line, out int count);

    [LibraryImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool AllowSetForegroundWindow(uint process);
}
