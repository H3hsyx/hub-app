using Hub.Widgets;

namespace Hub.Tests.Widgets;

public class SitesTests
{
    [Fact]
    public void AllerRetour()
    {
        var sites = new[] { new SiteEntry("YouTube", "https://www.youtube.com"), new SiteEntry("Wiki", "https://fr.wikipedia.org") };
        Assert.Equal(sites, SiteList.Parse(SiteList.Serialize(sites)));
    }

    [Theory]
    [InlineData(null)]
    [InlineData("{")]
    [InlineData("""[{"Name":"x","Url":null}]""")]
    [InlineData("""[{"Name":"x","Url":"javascript:alert(1)"}]""")]
    public void Parse_Invalide_IgnoreLesMauvaises(string? json) => Assert.Empty(SiteList.Parse(json));

    [Theory]
    [InlineData("youtube.com", "https://youtube.com/")]
    [InlineData("  https://www.twitch.tv/  ", "https://www.twitch.tv/")]
    [InlineData("http://192.168.1.1", "http://192.168.1.1/")]
    public void NormalizeUrl_Valide(string input, string expected) => Assert.Equal(expected, SiteList.NormalizeUrl(input));

    [Theory]
    [InlineData("")]
    [InlineData("javascript:alert(1)")]
    [InlineData("file:///C:/Windows")]
    [InlineData("pas une adresse")]
    public void NormalizeUrl_Refuse(string input) => Assert.Null(SiteList.NormalizeUrl(input));

    [Fact]
    public void NomParDefaut_DepuisLAdresse() => Assert.Equal("Youtube", SiteList.DefaultName("https://www.youtube.com/watch"));
}

public class WidgetHttpImageTests
{
    [Fact]
    public void ImageAutonome_MemesPixels_EtFigee() => Hub.Tests.Personnalisation.Sta.Run(() =>
    {
        // image decodee depuis un flux, comme une miniature telechargee
        var pixels = Enumerable.Range(0, 4 * 4 * 4).Select(i => (byte)i).ToArray();
        var source = System.Windows.Media.Imaging.BitmapSource.Create(4, 4, 96, 96, System.Windows.Media.PixelFormats.Bgra32, null, pixels, 16);
        var copy = WidgetHttp.Standalone(source);
        Assert.True(copy.IsFrozen);
        Assert.Equal((4, 4), (copy.PixelWidth, copy.PixelHeight));
        Assert.Equal(System.Windows.Media.PixelFormats.Pbgra32, copy.Format);
        Assert.NotSame(source, copy); // une copie : plus aucun lien avec le decodeur d'origine
    });
}
