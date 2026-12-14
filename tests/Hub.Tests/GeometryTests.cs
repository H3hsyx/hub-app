using System.Windows;
using Hub.Core;

namespace Hub.Tests;

public class GeometryTests
{
    private static readonly Size Screen = new(1536, 864);

    [Fact]
    public void ToPixels_Fractions()
    {
        var w = new WidgetInstance { X = .25, Y = .5, W = .5, H = .25 };
        Assert.Equal(new Rect(384, 432, 768, 216), Geometry.ToPixels(w, Screen));
    }

    [Fact]
    public void FromPixels_AllerRetour()
    {
        var w = new WidgetInstance { X = .123, Y = .456, W = .2, H = .3 };
        var copy = new WidgetInstance();
        Geometry.FromPixels(copy, Geometry.ToPixels(w, Screen), Screen);
        Assert.Equal(w.X, copy.X, 9);
        Assert.Equal(w.Y, copy.Y, 9);
        Assert.Equal(w.W, copy.W, 9);
        Assert.Equal(w.H, copy.H, 9);
    }

    [Fact]
    public void Clamp_DepasseADroite()
    {
        var w = new WidgetInstance { X = .9, Y = .1, W = .2, H = .2 };
        Geometry.Clamp(w);
        Assert.Equal(.8, w.X, 9);
    }

    [Fact]
    public void Clamp_Negatif()
    {
        var w = new WidgetInstance { X = -.1, Y = -.3, W = .2, H = .2 };
        Geometry.Clamp(w);
        Assert.Equal(0, w.X);
        Assert.Equal(0, w.Y);
    }

    [Fact]
    public void Clamp_TropPetit()
    {
        var w = new WidgetInstance { X = .1, Y = .1, W = .01, H = .2 };
        Geometry.Clamp(w);
        Assert.Equal(.05, w.W, 9);
    }

    [Fact]
    public void Clamp_TropGrand()
    {
        var w = new WidgetInstance { X = .3, Y = .1, W = 1.4, H = .2 };
        Geometry.Clamp(w);
        Assert.Equal(1, w.W);
        Assert.Equal(0, w.X);
    }

    [Fact]
    public void TailleStableEtAncrageDuCentreSurLesTroisResolutions()
    {
        var w = new WidgetInstance { X = 0.375, Y = 0.375, W = 0.25, H = 0.25 };
        foreach (var viewport in new[] { new Size(1920, 1080), new Size(2560, 1440), new Size(3840, 2160) })
        {
            var bounds = Geometry.ToViewport(w, viewport);
            Assert.Equal(384, bounds.Width);
            Assert.Equal(216, bounds.Height);
            Assert.Equal(viewport.Width / 2, bounds.Left + bounds.Width / 2);
            Assert.Equal(viewport.Height / 2, bounds.Top + bounds.Height / 2);
        }
    }

    [Fact]
    public void AncienneCarteAncreeAuCoinDroitResteAuCoinDroit()
    {
        var w = new WidgetInstance { X = 0.75, Y = 0.75, W = 0.25, H = 0.25 };
        var bounds = Geometry.ToViewport(w, new Size(2048, 1152)); // 2560 x 1440 a 125 %
        Assert.Equal(new Rect(1664, 936, 384, 216), bounds);
    }

    [Fact]
    public void RedimensionnementConserveLaTailleChoisieAuDelaDeLaReference()
    {
        var w = new WidgetInstance { X = 0.25, Y = 0.25, W = 0.25, H = 0.25 };
        var viewport = new Size(2560, 1440);
        var bounds = new Rect(160, 40, 1700, 950);
        Geometry.FromViewport(w, bounds, viewport);
        Assert.Equal(bounds, Geometry.ToViewport(w, viewport));

        var on4K = Geometry.ToViewport(w, new Size(3840, 2160));
        Assert.Equal(bounds.Size, on4K.Size);
    }

    [Fact]
    public void DeplacementSurPetitEcranNeReduitPasLaTaillePreferee()
    {
        var w = new WidgetInstance { Placement = new WidgetPlacement(1, 0.5, 1200, 200) };
        var small = new Size(700, 500);
        Geometry.FromViewport(w, new Rect(0, 0, 700, 200), small);
        Assert.Equal(new Rect(400, 0, 1200, 200), Geometry.ToViewport(w, new Size(1600, 900)));
    }

    [Fact]
    public void AgencementRange2K_RapetisseSurEcranHD()
    {
        // carte de droite d'une grille rangee en 2560x1440, affichee sur 1536x864 (facteur 0.6)
        var w = new WidgetInstance { Placement = new WidgetPlacement(1919.0 / (2560 - 609), 80.0 / (1440 - 205), 609, 205, 2560, 1440) };
        var r = Geometry.ToViewport(w, new Size(1536, 864));
        Assert.Equal(609 * 0.6, r.Width, 6);
        Assert.Equal(205 * 0.6, r.Height, 6);
        Assert.Equal(1919 * 0.6, r.X, 6);
        Assert.Equal(80 * 0.6, r.Y, 6);
        Assert.Equal(new Rect(1919, 80, 609, 205), Geometry.ToViewport(w, new Size(2560, 1440))); // taille d'origine sur le 2K
    }

    [Fact]
    public void RedimensionnerSurEcranHD_GardeLEchelleDu2K()
    {
        var w = new WidgetInstance { Placement = new WidgetPlacement(0, 0, 600, 200, 2560, 1440) };
        Geometry.FromViewport(w, new Rect(0, 0, 480, 120), new Size(1536, 864)); // 480 = 800 a l'echelle du 2K
        Assert.Equal(800, w.Placement!.Value.WidthDip, 6);
        Assert.Equal(2560, w.Placement!.Value.ViewportWidth);
        Assert.Equal(800, Geometry.ToViewport(w, new Size(2560, 1440)).Width, 6);
    }

    [Fact]
    public void ContenuReduitDuMemeFacteurQueLaCarte()
    {
        var w = new WidgetInstance { Placement = new WidgetPlacement(0, 0, 600, 200, 2560, 1440) };
        Assert.Equal(0.6, Geometry.ContentScale(w, new Size(1536, 864)), 6);
        Assert.Equal(1, Geometry.ContentScale(w, new Size(3840, 2160)));
    }
}
