using System.Windows;
using Hub.Core;

namespace Hub.Tests;

public class LayoutTemplatesTests
{
    private static List<WidgetInstance> MesWidgets() =>
        new[] { "clock", "notes", "pc", "notifications", "youtube", "sites", "apps", "twitch", "weather", "music" }
            .Select(t => new WidgetInstance { Type = t }).ToList();

    public static IEnumerable<object[]> Modeles() => LayoutTemplates.All.Select(t => new object[] { t.Id });

    [Theory]
    [MemberData(nameof(Modeles))]
    public void ChaqueModele_PlaceTout_DansLEcran_SansChevauchement(string id)
    {
        var screen = new Size(2560, 1440);
        var widgets = MesWidgets();
        var r = LayoutTemplates.Arrange(LayoutTemplates.All.Single(t => t.Id == id), widgets, screen);
        Assert.Equal(widgets.Count, r.Count);
        foreach (var a in r.Values)
        {
            Assert.True(a.Left >= 0 && a.Top >= 0 && a.Right <= screen.Width + 0.001 && a.Bottom <= screen.Height + 0.001, $"{a} hors ecran");
            Assert.True(a.Width > 40 && a.Height > 40);
        }
        var list = r.Values.ToList();
        for (var i = 0; i < list.Count; i++)
            for (var j = i + 1; j < list.Count; j++)
            {
                var inter = Rect.Intersect(list[i], list[j]);
                Assert.True(inter.IsEmpty || inter.Width * inter.Height < 1, $"{list[i]} chevauche {list[j]}");
            }
    }

    [Fact]
    public void TroisColonnes_YouTubeAuCentre_EtColonneVideSupprimee()
    {
        var screen = new Size(2560, 1440);
        var widgets = MesWidgets();
        var r = LayoutTemplates.Arrange(LayoutTemplates.All[0], widgets, screen);
        var yt = r[widgets.Single(w => w.Type == "youtube")];
        Assert.True(yt.Left > r[widgets.Single(w => w.Type == "clock")].Right);
        Assert.True(yt.Right < r[widgets.Single(w => w.Type == "apps")].Left);

        // sans YouTube : la colonne du centre disparait, les deux autres prennent toute la largeur
        var sans = widgets.Where(w => w.Type != "youtube").ToList();
        var r2 = LayoutTemplates.Arrange(LayoutTemplates.All[0], sans, screen);
        Assert.True(r2[sans.Single(w => w.Type == "clock")].Width > 1000);
    }

    [Fact]
    public void Aucun_Widget_RienAPlacer() =>
        Assert.Empty(LayoutTemplates.Arrange(LayoutTemplates.All[0], new List<WidgetInstance>(), new Size(1920, 1080)));

    [Fact]
    public void Assign_GardeLeRectangle_EtLEcranDeReference()
    {
        var w = new WidgetInstance();
        var screen = new Size(1536, 864);
        Geometry.Assign(w, new Rect(100, 50, 400, 300), screen);
        Assert.Equal(new Rect(100, 50, 400, 300), Geometry.ToViewport(w, screen));
        Assert.Equal(1536, w.Placement!.Value.ViewportWidth);
    }
}
