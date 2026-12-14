using System.Windows;

namespace Hub.Core;

public static class Geometry
{
    public const double MinFraction = 0.05;
    public const double MinWidgetSizeDip = 40;

    public static Rect ToPixels(WidgetInstance w, Size screen) =>
        new(w.X * screen.Width, w.Y * screen.Height, w.W * screen.Width, w.H * screen.Height);

    public static void FromPixels(WidgetInstance w, Rect px, Size screen)
    {
        w.X = px.X / screen.Width;
        w.Y = px.Y / screen.Height;
        w.W = px.Width / screen.Width;
        w.H = px.Height / screen.Height;
    }

    public static void Clamp(WidgetInstance w)
    {
        w.W = Math.Clamp(w.W, MinFraction, 1);
        w.H = Math.Clamp(w.H, MinFraction, 1);
        w.X = Math.Clamp(w.X, 0, 1 - w.W);
        w.Y = Math.Clamp(w.Y, 0, 1 - w.H);
    }

    public static Rect ToViewport(WidgetInstance w, Size viewport)
    {
        var placement = PreferredPlacement(w);
        var scale = Shrink(placement, viewport);
        var width = Math.Min(placement.WidthDip * scale, viewport.Width);
        var height = Math.Min(placement.HeightDip * scale, viewport.Height);
        return new Rect((viewport.Width - width) * placement.AnchorX, (viewport.Height - height) * placement.AnchorY,
                        width, height);
    }

    /// <summary>
    /// Ecran plus petit que celui ou l'agencement a ete range : toutes les cartes rapetissent du meme facteur,
    /// l'agencement reste le meme. Jamais d'agrandissement : sur un plus grand ecran les cartes gardent leur taille.
    /// </summary>
    public static double Shrink(WidgetPlacement p, Size viewport) =>
        p.ViewportWidth > 0 && p.ViewportHeight > 0 && viewport.Width > 0 && viewport.Height > 0
            ? Math.Min(1, Math.Min(viewport.Width / p.ViewportWidth, viewport.Height / p.ViewportHeight))
            : 1;

    /// <summary>Place la carte exactement sur ce rectangle ; l'ecran actuel devient son ecran de reference.</summary>
    public static void Assign(WidgetInstance w, Rect r, Size viewport)
    {
        var width = Math.Clamp(r.Width, Math.Min(MinWidgetSizeDip, viewport.Width), viewport.Width);
        var height = Math.Clamp(r.Height, Math.Min(MinWidgetSizeDip, viewport.Height), viewport.Height);
        double freeWidth = viewport.Width - width, freeHeight = viewport.Height - height;
        var x = Math.Clamp(r.X, 0, freeWidth);
        var y = Math.Clamp(r.Y, 0, freeHeight);
        w.Placement = new WidgetPlacement(freeWidth > 0 ? x / freeWidth : 0.5, freeHeight > 0 ? y / freeHeight : 0.5,
                                          width, height, viewport.Width, viewport.Height);
        FromPixels(w, new Rect(x, y, width, height), viewport);
        Clamp(w);
    }

    /// <summary>Facteur applique au contenu de la carte (le meme que pour sa taille).</summary>
    public static double ContentScale(WidgetInstance w, Size viewport) => Shrink(PreferredPlacement(w), viewport);

    public static void FromViewport(WidgetInstance w, Rect bounds, Size viewport)
    {
        var placement = PreferredPlacement(w);
        var scale = Shrink(placement, viewport);
        var width = Math.Clamp(bounds.Width, Math.Min(MinWidgetSizeDip, viewport.Width), viewport.Width);
        var height = Math.Clamp(bounds.Height, Math.Min(MinWidgetSizeDip, viewport.Height), viewport.Height);
        var freeWidth = viewport.Width - width;
        var freeHeight = viewport.Height - height;
        var x = Math.Clamp(bounds.X, 0, freeWidth);
        var y = Math.Clamp(bounds.Y, 0, freeHeight);
        // ecran de reference : celui deja connu (la carte reste a l'echelle des autres), sinon l'ecran actuel
        var known = placement.ViewportWidth > 0 && placement.ViewportHeight > 0;

        // Deplacer une carte temporairement limitee par le petit ecran conserve sa taille preferee.
        w.Placement = new WidgetPlacement(
            freeWidth > 0 ? x / freeWidth : placement.AnchorX,
            freeHeight > 0 ? y / freeHeight : placement.AnchorY,
            width == Math.Min(placement.WidthDip * scale, viewport.Width) ? placement.WidthDip : width / scale,
            height == Math.Min(placement.HeightDip * scale, viewport.Height) ? placement.HeightDip : height / scale,
            known ? placement.ViewportWidth : viewport.Width,
            known ? placement.ViewportHeight : viewport.Height);

        FromPixels(w, new Rect(x, y, width, height), viewport);
        Clamp(w);
    }

    private static WidgetPlacement PreferredPlacement(WidgetInstance w)
    {
        var width = Math.Clamp(w.W, MinFraction, 1);
        var height = Math.Clamp(w.H, MinFraction, 1);
        var legacy = new WidgetPlacement(
            width < 1 ? ClampAnchor(w.X / (1 - width)) : 0.5,
            height < 1 ? ClampAnchor(w.Y / (1 - height)) : 0.5,
            width * ScreenMath.ReferenceSize.Width,
            height * ScreenMath.ReferenceSize.Height);
        if (w.Placement is not { } native) return legacy;

        return new WidgetPlacement(ClampAnchor(native.AnchorX), ClampAnchor(native.AnchorY),
            ValidSize(native.WidthDip, legacy.WidthDip), ValidSize(native.HeightDip, legacy.HeightDip),
            ValidViewport(native.ViewportWidth), ValidViewport(native.ViewportHeight));
    }

    private static double ClampAnchor(double anchor) => double.IsFinite(anchor) ? Math.Clamp(anchor, 0, 1) : 0.5;

    private static double ValidViewport(double size) => double.IsFinite(size) && size > 0 ? size : 0;

    private static double ValidSize(double size, double fallback) =>
        double.IsFinite(size) && size > 0 ? Math.Max(MinWidgetSizeDip, size) : fallback;
}
