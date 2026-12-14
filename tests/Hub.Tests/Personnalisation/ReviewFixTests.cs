using System.IO;
using System.Windows;
using Hub.Core;

namespace Hub.Tests.Personnalisation;

public sealed class ReviewFixTests : IDisposable
{
    private readonly string _dir = Path.Combine(Path.GetTempPath(), "HubTests", Guid.NewGuid().ToString());
    public void Dispose() { if (Directory.Exists(_dir)) Directory.Delete(_dir, true); }

    [Theory]
    [InlineData("sc#1")]
    [InlineData("sc#")]
    [InlineData("#12")]
    public void ParseColor_JamaisDException(string s) => Assert.Null(TextStyleResolver.ParseColor(s));

    [Fact]
    public void Load_CouleursScRgb_PasDePlantage()
    {
        Directory.CreateDirectory(_dir);
        var p = Path.Combine(_dir, "layout.json");
        File.WriteAllText(p, """{"Widgets":[{"Type":"clock","Style":{"Background":"sc#1"},"TextStyles":{"time":{"Color":"sc#"}}}]}""");
        var l = new LayoutStore(p).Load();
        Assert.Equal("#FFFFFF", l.Widgets[0].Style.Background);
    }

    [Fact]
    public void Gras_Desactive_RevientALEpaisseurDOrigine()
    {
        Assert.Null(TextStyleResolver.BoldOff(FontWeights.Light));    // l'heure fine redevient fine
        Assert.Null(TextStyleResolver.BoldOff(FontWeights.SemiBold));
        Assert.False(TextStyleResolver.BoldOff(FontWeights.Bold));    // partie grasse d'origine : on force « normal »
    }
}
