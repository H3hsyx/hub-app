using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace Hub.Windows;

// Une copie de la capture, bornée et commune à toutes les surfaces réfractantes.
internal sealed class GlassPixels
{
    private readonly byte[] _pixels;
    private readonly int _width, _height;

    public GlassPixels(BitmapSource source)
    {
        const double maxEdge = 1600;
        var scale = maxEdge / Math.Max(source.PixelWidth, source.PixelHeight);
        if (scale < 1)
            source = new TransformedBitmap(source, new ScaleTransform(scale, scale));
        if (source.Format != PixelFormats.Bgra32)
            source = new FormatConvertedBitmap(source, PixelFormats.Bgra32, null, 0);
        _width = source.PixelWidth;
        _height = source.PixelHeight;
        _pixels = new byte[_width * _height * 4];
        source.CopyPixels(_pixels, _width * 4, 0);
    }

    public void Sample(double u, double v, Span<byte> pixel, byte alpha)
    {
        var x = Math.Clamp(u * _width - 0.5, 0, _width - 1);
        var y = Math.Clamp(v * _height - 0.5, 0, _height - 1);
        var left = (int)x;
        var top = (int)y;
        var right = Math.Min(left + 1, _width - 1);
        var bottom = Math.Min(top + 1, _height - 1);
        var fx = x - left;
        var fy = y - top;
        var tl = (top * _width + left) * 4;
        var tr = (top * _width + right) * 4;
        var bl = (bottom * _width + left) * 4;
        var br = (bottom * _width + right) * 4;
        for (int channel = 0; channel < 3; channel++)
        {
            var upper = _pixels[tl + channel] * (1 - fx) + _pixels[tr + channel] * fx;
            var lower = _pixels[bl + channel] * (1 - fx) + _pixels[br + channel] * fx;
            pixel[channel] = (byte)((upper * (1 - fy) + lower * fy) * alpha / 255 + 0.5);
        }
        pixel[3] = alpha;
    }

    public double Luminance(Rect sample)
    {
        Span<byte> pixel = stackalloc byte[4];
        double sum = 0;
        for (int y = 1; y <= 3; y++)
        for (int x = 1; x <= 3; x++)
        {
            Sample(sample.X + sample.Width * x / 4, sample.Y + sample.Height * y / 4, pixel, 255);
            sum += pixel[2] * 0.2126 + pixel[1] * 0.7152 + pixel[0] * 0.0722;
        }
        return sum / (9 * 255);
    }
}

internal sealed class GlassRefraction
{
    private WriteableBitmap? _bitmap;
    private byte[] _pixels = Array.Empty<byte>();

    public BitmapSource Render(GlassPixels desktop, Rect sample, Size size, double radius)
    {
        var scale = Math.Min(0.9, Math.Min(700 / size.Width, 440 / size.Height));
        var width = Math.Max(1, (int)Math.Ceiling(size.Width * scale));
        var height = Math.Max(1, (int)Math.Ceiling(size.Height * scale));
        if (_bitmap?.PixelWidth != width || _bitmap.PixelHeight != height)
        {
            _bitmap = new WriteableBitmap(width, height, 96, 96, PixelFormats.Pbgra32, null);
            _pixels = new byte[width * height * 4];
        }
        else
            Array.Clear(_pixels);

        var rim = Math.Clamp(Math.Min(size.Width, size.Height) * 0.12, 4, 23);
        var stepX = size.Width / width;
        var stepY = size.Height / height;
        var side = Math.Min(width / 2, (int)Math.Ceiling((radius + rim) / stepX));
        for (int y = 0; y < height; y++)
        {
            var localY = (y + 0.5) * stepY - size.Height / 2;
            bool nearCorner = Math.Abs(localY) >= size.Height / 2 - radius - rim;
            for (int x = 0; x < width; x++)
            {
                if (!nearCorner && x == side && width - side > x)
                    x = width - side;
                if (x >= width) break;
                var localX = (x + 0.5) * stepX - size.Width / 2;
                var qx = Math.Abs(localX) - (size.Width / 2 - radius);
                var qy = Math.Abs(localY) - (size.Height / 2 - radius);
                var cornerX = Math.Max(qx, 0);
                var cornerY = Math.Max(qy, 0);
                var cornerDistance = Math.Sqrt(cornerX * cornerX + cornerY * cornerY);
                var depth = radius - cornerDistance - Math.Min(Math.Max(qx, qy), 0);
                if (depth <= 0 || depth >= rim) continue;

                // La normale du contour arrondi courbe l'image dans chaque direction du biseau.
                double normalX = cornerDistance > 0 ? cornerX / cornerDistance : qx >= qy ? 1 : 0;
                double normalY = cornerDistance > 0 ? cornerY / cornerDistance : qx >= qy ? 0 : 1;
                var fraction = depth / rim;
                var offset = rim * (0.32 + Math.Sin(Math.PI * fraction)) * (1 - fraction);
                var opacity = Smooth(0, 0.16, fraction) * (1 - Smooth(0.30, 1, fraction)) * 0.92;
                var u = ((x + 0.5) * stepX + Math.CopySign(normalX * offset, localX)) / size.Width;
                var v = ((y + 0.5) * stepY + Math.CopySign(normalY * offset, localY)) / size.Height;
                desktop.Sample(sample.X + sample.Width * u, sample.Y + sample.Height * v,
                    _pixels.AsSpan((y * width + x) * 4, 4), (byte)Math.Round(opacity * 255));
            }
        }

        _bitmap.WritePixels(new Int32Rect(0, 0, width, height), _pixels, width * 4, 0);
        return _bitmap;
    }

    private static double Smooth(double start, double end, double position)
    {
        var t = Math.Clamp((position - start) / (end - start), 0, 1);
        return t * t * (3 - 2 * t);
    }
}
