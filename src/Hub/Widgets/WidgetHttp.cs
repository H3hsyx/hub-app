using System.IO;
using System.Net.Http;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace Hub.Widgets;

/// <summary>Client web partage par les widgets (un seul pour toute l'app : pas d'epuisement des connexions).</summary>
public static class WidgetHttp
{
    public static readonly HttpClient Client = Create();

    private static HttpClient Create()
    {
        var c = new HttpClient { Timeout = TimeSpan.FromSeconds(10) };
        c.DefaultRequestHeaders.UserAgent.ParseAdd("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Hub/1.0");
        return c;
    }

    /// <summary>Telecharge une petite image (miniature, icone) ; null en cas d'echec. Decodee a la largeur demandee.</summary>
    public static async Task<ImageSource?> ImageAsync(string url, int decodeWidth)
    {
        try
        {
            var bytes = await Client.GetByteArrayAsync(url);
            if (bytes.Length == 0 || bytes.Length > 2_000_000) return null;
            using var ms = new MemoryStream(bytes);
            var decoder = BitmapDecoder.Create(ms, BitmapCreateOptions.None, BitmapCacheOption.OnLoad);
            // icone a plusieurs tailles : la plus grande
            BitmapSource frame = decoder.Frames.OrderByDescending(f => f.PixelWidth).First();
            if (frame.PixelWidth > decodeWidth)
                frame = new TransformedBitmap(frame, new ScaleTransform((double)decodeWidth / frame.PixelWidth, (double)decodeWidth / frame.PixelWidth));
            return Standalone(frame);
        }
        catch (Exception) { return null; } // reseau, format inconnu, image abimee : pas d'image
    }

    /// <summary>
    /// Copie les pixels dans une image autonome. Mesure : l'image renvoyee par le decodeur gardait le decodeur
    /// Windows et ses tampons (~4 Mo par miniature JPEG), soit ~85 Mo pour le seul widget YouTube.
    /// </summary>
    internal static BitmapSource Standalone(BitmapSource source)
    {
        var converted = new FormatConvertedBitmap(source, PixelFormats.Pbgra32, null, 0);
        var stride = converted.PixelWidth * 4;
        var pixels = new byte[stride * converted.PixelHeight];
        converted.CopyPixels(pixels, stride, 0);
        var copy = BitmapSource.Create(converted.PixelWidth, converted.PixelHeight, 96, 96, PixelFormats.Pbgra32, null, pixels, stride);
        copy.Freeze();
        return copy;
    }
}
