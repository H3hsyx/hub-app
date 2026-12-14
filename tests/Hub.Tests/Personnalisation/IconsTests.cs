using System.Windows.Media;
using Hub.Widgets;

namespace Hub.Tests.Personnalisation;

public class IconsTests
{
    public static readonly string[] Names =
        { "clock", "music", "apps", "bell", "pc", "sun", "timer", "calendar", "note", "globe", "video", "live", "volume", "mute", "lock", "moon", "camera", "plus", "gear", "close",
          "prev", "next", "play", "pause", "reset", "chevronLeft", "chevronRight" };

    [Fact]
    public void ToutesLesIcones_SeLisent() => Sta.Run(() =>
    {
        foreach (var n in Names)
        {
            Assert.NotEqual("M0,0", Icons.Get(n));
            Geometry.Parse(Icons.Get(n));
        }
    });

    [Fact]
    public void IconeInconnue_TraceVide() => Assert.Equal("M0,0", Icons.Get("nimporte"));

    [Fact]
    public void Catalogue_ChaqueTypeAUneIcone() =>
        Assert.All(WidgetCatalog.All, t => Assert.NotEqual("M0,0", Icons.Get(t.Icon)));
}
