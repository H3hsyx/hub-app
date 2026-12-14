using Hub.Widgets;

namespace Hub.Tests.Widgets;

public class CatalogTests
{
    [Fact]
    public void Ids_Uniques() =>
        Assert.Equal(WidgetCatalog.All.Count, WidgetCatalog.All.Select(t => t.Id).Distinct().Count());

    [Fact]
    public void Ordre_Selecteur() =>
        Assert.Equal(new[] { "clock", "clockweather", "music", "spotify", "spotify-lyrics", "youtube", "twitch", "launcher", "apps", "sites", "notifications", "pc", "system", "weather", "timer", "calendar", "notes" }, WidgetCatalog.All.Select(t => t.Id));

    [Fact]
    public void Tailles_DansLEcran() =>
        Assert.All(WidgetCatalog.All, t =>
        {
            Assert.InRange(t.DefaultW, 0.01, 1);
            Assert.InRange(t.DefaultH, 0.01, 1);
        });
}
