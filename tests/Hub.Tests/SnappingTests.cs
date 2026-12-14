using System.Windows;
using Hub.Core;

namespace Hub.Tests;

public class SnappingTests
{
    private static readonly Size Screen = new(1920, 1080);

    [Fact]
    public void SAccroche_JusteApresUneAutreCarte_AvecLEcartStandard()
    {
        var other = new Rect(100, 100, 300, 200);
        var r = Snapping.Snap(new Rect(423, 140, 200, 100), new[] { other }, Screen, resize: false);
        Assert.Equal(416, r.Rect.X);            // 400 + ecart 16
        Assert.Equal(new[] { 416.0 }, r.VerticalGuides);
    }

    [Fact]
    public void SAligneSurLeHautDUneAutreCarte()
    {
        var r = Snapping.Snap(new Rect(700, 106, 200, 100), new[] { new Rect(100, 100, 300, 200) }, Screen, resize: false);
        Assert.Equal(100, r.Rect.Y);
        Assert.Equal(new[] { 100.0 }, r.HorizontalGuides);
    }

    [Fact]
    public void Loin_DeTout_NeBougePas()
    {
        var moving = new Rect(800, 500, 200, 100);
        var r = Snapping.Snap(moving, new[] { new Rect(100, 100, 300, 200) }, Screen, resize: false);
        Assert.Equal(moving, r.Rect);
        Assert.Empty(r.VerticalGuides);
        Assert.Empty(r.HorizontalGuides);
    }

    [Fact]
    public void Redimensionner_AccrocheLeBordDroitALaMarge()
    {
        var r = Snapping.Snap(new Rect(1500, 100, 398, 200), Array.Empty<Rect>(), Screen, resize: true);
        Assert.Equal(1500, r.Rect.X);           // le coin haut gauche ne bouge pas
        Assert.Equal(1920 - 16, r.Rect.Right);
    }

    [Fact]
    public void Chevauchement()
    {
        Assert.True(Snapping.Overlaps(new Rect(0, 0, 100, 100), new Rect(50, 50, 100, 100)));
        Assert.False(Snapping.Overlaps(new Rect(0, 0, 100, 100), new Rect(116, 0, 100, 100)));
    }

    [Fact]
    public void Historique_AnnulerRetablir_PositionEtCartesRetirees()
    {
        var a = new WidgetInstance { Type = "clock", X = 0.1 };
        var b = new WidgetInstance { Type = "notes", X = 0.5 };
        var widgets = new List<WidgetInstance> { a, b };
        var history = new LayoutHistory(LayoutSnapshot.Capture(widgets));

        a.X = 0.3; history.Commit(LayoutSnapshot.Capture(widgets));    // deplacement
        widgets.Remove(b); history.Commit(LayoutSnapshot.Capture(widgets)); // retrait

        var (add, remove) = LayoutHistory.Restore(history.Undo()!, widgets);
        Assert.Equal(new[] { b }, add);   // b revient
        Assert.Empty(remove);
        widgets.Add(b);

        LayoutHistory.Restore(history.Undo()!, widgets);
        Assert.Equal(0.1, a.X);           // position d'origine

        LayoutHistory.Restore(history.Redo()!, widgets);
        Assert.Equal(0.3, a.X);
        Assert.True(history.CanRedo);
    }

    [Fact]
    public void Historique_SansChangement_RienAAnnuler()
    {
        var widgets = new List<WidgetInstance> { new() { Type = "clock" } };
        var history = new LayoutHistory(LayoutSnapshot.Capture(widgets));
        history.Commit(LayoutSnapshot.Capture(widgets));
        Assert.False(history.CanUndo);
    }
}

public class WidgetShapeTests
{
    [Theory]
    [InlineData(180, 120, WidgetSizeClass.Compact)]
    [InlineData(320, 200, WidgetSizeClass.Medium)]
    [InlineData(600, 400, WidgetSizeClass.Large)]
    [InlineData(150, 400, WidgetSizeClass.Compact)]
    public void Classes(double w, double h, WidgetSizeClass expected) => Assert.Equal(expected, WidgetShape.Of(w, h).Size);

    [Fact]
    public void Orientation()
    {
        Assert.True(WidgetShape.Of(600, 200).Horizontal);
        Assert.True(WidgetShape.Of(200, 400).Vertical);
        Assert.False(WidgetShape.Of(300, 300).Horizontal);
    }

    [Fact]
    public void Hysteresis_PasDAllerRetourAutourDuSeuil()
    {
        var medium = WidgetShape.Of(300, 160);                      // juste au-dessus du seuil compact (150 + 0)
        Assert.Equal(WidgetSizeClass.Medium, medium.Size);
        Assert.Equal(WidgetSizeClass.Medium, WidgetShape.Of(300, 146, medium).Size); // 4 sous le seuil : reste moyen
        Assert.Equal(WidgetSizeClass.Compact, WidgetShape.Of(300, 140, medium).Size);
    }
}

public class WidgetShapeBannerTests
{
    [Fact]
    public void Bandeau() { Assert.True(WidgetShape.Of(528, 88).Banner); Assert.False(WidgetShape.Of(248, 118).Banner); }
}
