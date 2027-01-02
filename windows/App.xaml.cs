using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using Microsoft.UI.Xaml;
using uniffi.say_so;

namespace Desktop;

public partial class App : Application
{
    /// <summary>First of all, so that whatever crashes later is noticed. Beside this thread, which has a window to make.</summary>
    private readonly Task<SaySo> starting = Task.Run(StartSaySo);
    private Window? window;

    public App()
    {
        InitializeComponent();
        SaySoWindows.WatchThisThread();
        UnhandledException += (_, args) => SaySoWindows.Threw(args.Exception);
    }

    internal static string Name { get; } = typeof(App).Assembly.GetName().Name!;
    internal static string Version { get; } = typeof(App).Assembly.GetName().Version!.ToString(3);
    internal static string Id { get; } = Data("Id");
    internal static string Site { get; } = Data("Site");
    internal static string Source { get; } = Data("Source");
    /// <summary>For finished files that wait to be saved. Each copy of the program, such as an installed and a portable one, has its own, as
    /// it empties it when it starts. A path itself can't be a folder's name, and 16 of the 64 letters are enough to tell a few apart.</summary>
    internal static string Results { get; } = Path.Combine(Path.GetTempPath(), Id,
        Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(AppContext.BaseDirectory.ToUpperInvariant())))[..16]);
    /// <summary>Of the names of files that the app opens, with their dots.</summary>
    internal static string[] Endings { get; } = Data("Endings").Split(';');

    private static string Data(string key) => typeof(App).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(data => data.Key == key).Value!;

    private static SaySo StartSaySo()
    {
        var app = CropTopAppMethods.ReportsApp();
        var local = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
        return SaySoWindows.Start(app.Server, app.Name, app.Version, app.Build, Path.Combine(local, Id, CropTopAppMethods.ReportsFolder()));
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        window = new MainWindow(starting);
        window.Activate();
    }
}
