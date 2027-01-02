using System.Runtime.InteropServices;
using System.Runtime.InteropServices.Marshalling;
using System.Runtime.InteropServices.WindowsRuntime;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.Graphics.Imaging;
using Windows.Storage;
using Windows.Storage.Streams;
using WinRT;

namespace Desktop;

/// <summary>A picture that somebody chose, dropped or pasted. The core asks for it on its own thread.</summary>
/// <param name="path">Where it lies. Null for one that isn't a file, or that only the program it comes from can reach.</param>
internal sealed partial class ChosenPicture(string name, string? path, Func<Task<IRandomAccessStream>> open) : Chosen
{
    internal static ChosenPicture At(string path) =>
        new(System.IO.Path.GetFileName(path), path, () => Task.FromResult(File.OpenRead(path).AsRandomAccessStream()));

    internal static ChosenPicture Of(StorageFile file) =>
        file.Path != "" ? At(file.Path) : new(file.Name, null, async () => await file.OpenReadAsync());

    public string Name() => name;

    public string? Path() => path;

    public byte[]? Read(ulong most) => Try(async file =>
    {
        // .NET has no longer arrays, however much memory there is.
        if (file.Size > Math.Min(most, (ulong)Array.MaxLength)) return null;
        var bytes = new byte[file.Size];
        await file.AsStreamForRead().ReadExactlyAsync(bytes);
        return bytes;
    });

    public Pixels? Decode(ulong most) => Try(file => Decoded(file, most));

    /// <summary>Null if it can't be read, which the core then says.</summary>
    private T? Try<T>(Func<IRandomAccessStream, Task<T?>> work) where T : class
    {
        try
        {
            return Task.Run(async () =>
            {
                using var file = await open();
                return await work(file);
            }).GetAwaiter().GetResult();
        }
        catch (Exception e) when (Trouble.IsFromOutside(e))
        {
            return null;
        }
    }

    /// <summary>What only Windows can open, such as an iPhone's HEIC and the raw files of cameras, if it has Microsoft's extension for it.</summary>
    private static async Task<Pixels?> Decoded(IRandomAccessStream file, ulong most)
    {
        var all = await BitmapDecoder.CreateAsync(file);
        IBitmapFrameWithSoftwareBitmap photo = all;
        // An icon holds the same picture at many sizes, often the smallest first
        for (uint i = 0; all.DecoderInformation.CodecId == BitmapDecoder.IcoDecoderId && i < all.FrameCount; i++)
        {
            var other = await all.GetFrameAsync(i);
            if (other.PixelWidth > photo.PixelWidth) photo = other;
        }
        var share = Math.Min(1, Math.Sqrt(most / ((double)photo.PixelWidth * photo.PixelHeight)));
        var smaller = new BitmapTransform
        {
            ScaledWidth = (uint)(photo.PixelWidth * share),
            ScaledHeight = (uint)(photo.PixelHeight * share),
            InterpolationMode = BitmapInterpolationMode.Fant,
        };
        using var bitmap = await photo.GetSoftwareBitmapAsync(BitmapPixelFormat.Rgba8, BitmapAlphaMode.Straight, smaller,
            ExifOrientationMode.RespectExifOrientation, ColorManagementMode.ColorManageToSRgb);
        var pixels = new Pixels((uint)bitmap.PixelWidth, (uint)bitmap.PixelHeight);
        Copy(bitmap, pixels);
        return pixels;
    }

    private static unsafe void Copy(SoftwareBitmap bitmap, Pixels pixels)
    {
        using var held = bitmap.LockBuffer(BitmapBufferAccessMode.Read);
        using var bytes = held.CreateReference();
        bytes.As<IMemoryBufferByteAccess>().GetBuffer(out var from, out _);
        var layout = held.GetPlaneDescription(0);
        var row = bitmap.PixelWidth * 4L;
        // Rows may be longer there than what's in them
        for (var y = 0; y < bitmap.PixelHeight; y++)
        {
            System.Buffer.MemoryCopy(from + layout.StartIndex + (long)y * layout.Stride, (byte*)pixels.Address() + y * row, row, row);
        }
    }
}

/// <summary>From Windows' memorybuffer.h. C# has no type for it.</summary>
[GeneratedComInterface, Guid("5B0D3235-4DBA-4D44-865E-8F1D0E4FD04D")]
internal unsafe partial interface IMemoryBufferByteAccess
{
    void GetBuffer(out byte* buffer, out uint capacity);
}

/// <summary>From the core's pixels to what Windows shows and copies.</summary>
internal static class Bitmaps
{
    /// <summary>To be called on the window's thread. The pixels aren't usable afterwards.</summary>
    internal static async Task<WriteableBitmap> Of(Pixels pixels)
    {
        await Task.Run(() => ForScreen(pixels));
        return Shown(pixels);
    }

    /// <summary>The picture, then the same at half the size and so on, down to about what a small window shows.</summary>
    internal static async Task<WriteableBitmap[]> Levels(Pixels pixels)
    {
        const uint Small = 256;
        var levels = await Task.Run(() =>
        {
            ForScreen(pixels);
            List<Pixels> levels = [pixels];
            while (levels[^1] is var last && Math.Min(last.Width(), last.Height()) >= 2 * Small) levels.Add(Half(last));
            return levels;
        });
        return [.. levels.Select(Shown)];
    }

    private static unsafe Span<uint> All(Pixels pixels) => new((void*)pixels.Address(), checked((int)(pixels.Width() * pixels.Height())));

    /// <summary>Windows wants blue first, and see-through colours multiplied.</summary>
    private static void ForScreen(Pixels pixels)
    {
        foreach (ref var pixel in All(pixels))
        {
            var (red, green, blue, alpha) = (pixel & 0xFF, pixel >> 8 & 0xFF, pixel >> 16 & 0xFF, pixel >> 24);
            // With half of 255 added, the division rounds
            if (alpha != 255) (red, green, blue) = ((red * alpha + 127) / 255, (green * alpha + 127) / 255, (blue * alpha + 127) / 255);
            pixel = alpha << 24 | red << 16 | green << 8 | blue;
        }
    }

    /// <summary>Each pixel is the average of four.</summary>
    private static Pixels Half(Pixels pixels)
    {
        var half = new Pixels(pixels.Width() / 2, pixels.Height() / 2);
        var from = All(pixels);
        var to = All(half);
        var (wide, width) = ((int)pixels.Width(), (int)half.Width());
        // Two of the four colours at a time: the byte between them has room for the sum
        const uint Two = 0x00FF00FF;
        for (var y = 0; y < (int)half.Height(); y++)
        {
            var above = from.Slice(2 * y * wide, wide);
            var below = from.Slice((2 * y + 1) * wide, wide);
            var row = to.Slice(y * width, width);
            for (var x = 0; x < width; x++)
            {
                var (a, b, c, d) = (above[2 * x], above[2 * x + 1], below[2 * x], below[2 * x + 1]);
                var low = (a & Two) + (b & Two) + (c & Two) + (d & Two) >> 2 & Two;
                var high = (a >> 8 & Two) + (b >> 8 & Two) + (c >> 8 & Two) + (d >> 8 & Two) >> 2 & Two;
                row[x] = high << 8 | low;
            }
        }
        return half;
    }

    private static WriteableBitmap Shown(Pixels pixels)
    {
        var bitmap = new WriteableBitmap((int)pixels.Width(), (int)pixels.Height());
        using (var to = bitmap.PixelBuffer.AsStream()) to.Write(MemoryMarshal.AsBytes(All(pixels)));
        pixels.Dispose();
        return bitmap;
    }

    /// <summary>As a PNG, which every program can paste, whatever the finished file is.</summary>
    internal static async Task<IRandomAccessStream> Png(Pixels pixels)
    {
        var png = new InMemoryRandomAccessStream();
        var writer = await BitmapEncoder.CreateAsync(BitmapEncoder.PngEncoderId, png);
        const double Dpi = 96; // As a screen's. A clipboard has no other
        writer.SetPixelData(BitmapPixelFormat.Rgba8, BitmapAlphaMode.Straight, pixels.Width(), pixels.Height(), Dpi, Dpi, MemoryMarshal.AsBytes(All(pixels)).ToArray());
        await writer.FlushAsync();
        pixels.Dispose();
        return png;
    }
}
