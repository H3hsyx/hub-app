using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Effects;
using System.Windows.Media.Imaging;

namespace Hub.Windows;

internal sealed record GlassBackdrop(BitmapSource Source, BitmapSource Frosted, DpiScale Dpi, GlassPixels Pixels)
{
    // Une seule preparation par ouverture, partagee par toutes les cartes.
    public static GlassBackdrop Create(BitmapSource source, DpiScale dpi)
    {
        var width = source.PixelWidth / dpi.DpiScaleX;
        var height = source.PixelHeight / dpi.DpiScaleY;
        // Le fond est déjà défocalisé : limiter sa résolution réduit le coût d'ouverture en 4K.
        var scale = Math.Min(0.30, 768 / Math.Max(width, height));
        var size = new Size(Math.Ceiling(width * scale), Math.Ceiling(height * scale));
        var radius = 90 * scale; // verre plus homogene : plus de bandes laissees par les lignes de texte
        // Le flou rend les bords transparents (le fond net transparaissait en haut des cartes) :
        // on prolonge l'image en miroir au-dela de ses bords, puis on ne garde que la zone d'origine.
        var pad = Math.Ceiling(radius * 1.5);
        var image = new System.Windows.Shapes.Rectangle
        {
            Width = size.Width + 2 * pad, Height = size.Height + 2 * pad, Margin = new Thickness(-pad),
            Fill = new ImageBrush(source)
            {
                TileMode = TileMode.FlipXY, Stretch = Stretch.Fill,
                ViewportUnits = BrushMappingMode.Absolute, Viewport = new Rect(pad, pad, size.Width, size.Height),
            },
            Effect = new BlurEffect { Radius = radius, RenderingBias = RenderingBias.Quality },
        };
        image.Measure(new Size(size.Width + 2 * pad, size.Height + 2 * pad));
        image.Arrange(new Rect(-pad, -pad, size.Width + 2 * pad, size.Height + 2 * pad));
        var bitmap = new RenderTargetBitmap((int)size.Width, (int)size.Height, 96, 96, PixelFormats.Pbgra32);
        bitmap.Render(image);
        bitmap.Freeze();
        // le biseau refracte la version floutee : avec la capture nette, on lisait le texte derriere sur le contour
        return new GlassBackdrop(source, bitmap, dpi, new GlassPixels(bitmap));
    }
}
