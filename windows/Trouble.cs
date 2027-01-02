using System.Runtime.InteropServices;

namespace Desktop;

internal static class Trouble
{
    /// <summary>What a file, another program or a part of Windows can cause at any time, unlike a mistake in this app: a program that ends
    /// while its picture is being pasted, a drive that is pulled out, a decoder that gives up.</summary>
    internal static bool IsFromOutside(Exception e) =>
        e is IOException or UnauthorizedAccessException or COMException or ArgumentException or NotSupportedException or OperationCanceledException;
}
