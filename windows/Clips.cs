using System.Runtime.InteropServices;
using Windows.ApplicationModel.DataTransfer;

namespace Desktop;

internal static class Clips
{
    /// <summary>Puts something on the clipboard, where it outlives the app. False while another program holds the clipboard.</summary>
    internal static bool Put(Action<DataPackage> fill)
    {
        var data = new DataPackage { RequestedOperation = DataPackageOperation.Copy };
        fill(data);
        try
        {
            Clipboard.SetContent(data);
            Clipboard.Flush();
            return true;
        }
        catch (COMException)
        {
            return false;
        }
    }
}
