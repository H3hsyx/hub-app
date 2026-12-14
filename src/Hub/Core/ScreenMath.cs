using System.Windows;

namespace Hub.Core;

public static class ScreenMath
{
    // Taille de reference servant a lire les dispositions creees avant le rendu natif.
    public static readonly Size ReferenceSize = new(1536, 864);

    /// <summary>
    /// Rectangle en pixels physiques -> coordonnees WPF dans le hub sur monitorPx ;
    /// null s'il n'est pas sur cet ecran (ex. bouton de la barre sur l'autre ecran).
    /// </summary>
    public static Rect? ToLogical(Rect rectPx, Rect monitorPx, DpiScale dpi)
    {
        if (!monitorPx.Contains(new Point(rectPx.X + rectPx.Width / 2, rectPx.Y + rectPx.Height / 2))) return null;
        return new Rect((rectPx.X - monitorPx.X) / dpi.DpiScaleX, (rectPx.Y - monitorPx.Y) / dpi.DpiScaleY,
                        rectPx.Width / dpi.DpiScaleX, rectPx.Height / dpi.DpiScaleY);
    }
}
