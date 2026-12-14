using Hub.Widgets;

namespace Hub.Tests.Widgets;

public class YouTubeTests
{
    private const string Feed = """
<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns:yt="http://www.youtube.com/xml/schemas/2015" xmlns:media="http://search.yahoo.com/mrss/" xmlns="http://www.w3.org/2005/Atom">
 <title>Le Monde</title>
 <entry>
  <yt:videoId>EP9AyuO91Qc</yt:videoId>
  <title>Grève du 1er décembre</title>
  <author><name>Le Monde</name></author>
  <published>2026-12-01T19:15:39+00:00</published>
  <media:group><media:thumbnail url="https://i2.ytimg.com/vi/EP9AyuO91Qc/hqdefault.jpg" width="480" height="360"/></media:group>
 </entry>
 <entry>
  <yt:videoId>AAAAAAAAAAA</yt:videoId>
  <title>Plus ancienne</title>
  <author><name>Le Monde</name></author>
  <published>2026-11-30T08:00:00+00:00</published>
 </entry>
</feed>
""";

    [Fact]
    public void ParseFeed_Videos()
    {
        var v = YouTubeApi.ParseFeed(Feed);
        Assert.Equal(2, v.Count);
        Assert.Equal("EP9AyuO91Qc", v[0].Id);
        Assert.Equal("Grève du 1er décembre", v[0].Title);
        Assert.Equal("Le Monde", v[0].Channel);
        Assert.Equal(new DateTimeOffset(2026, 12, 1, 19, 15, 39, TimeSpan.Zero), v[0].Published);
        Assert.Equal("https://i.ytimg.com/vi/EP9AyuO91Qc/mqdefault.jpg", v[0].Thumbnail);
        Assert.Equal("https://www.youtube.com/watch?v=EP9AyuO91Qc", v[0].Url);
    }

    [Theory]
    [InlineData("")]
    [InlineData("pas du xml")]
    [InlineData("<feed></feed>")]
    public void ParseFeed_Invalide_Vide(string xml) => Assert.Empty(YouTubeApi.ParseFeed(xml));

    [Fact]
    public void ChannelIdDansLaPage_Canonique()
    {
        var html = """<a href="/channel/UCzzzzzzzzzzzzzzzzzzzzzz">autre</a><link rel="canonical" href="https://www.youtube.com/channel/UCYpRDnhk5H8h16jpS84uqsA">""";
        Assert.Equal("UCYpRDnhk5H8h16jpS84uqsA", YouTubeApi.ChannelIdFromPage(html));
    }

    [Fact]
    public void ChannelIdDansLaPage_Absent() => Assert.Null(YouTubeApi.ChannelIdFromPage("<html>consentement</html>"));

    [Theory]
    [InlineData("UCYpRDnhk5H8h16jpS84uqsA", "UCYpRDnhk5H8h16jpS84uqsA", null)]
    [InlineData("https://www.youtube.com/channel/UCYpRDnhk5H8h16jpS84uqsA", "UCYpRDnhk5H8h16jpS84uqsA", null)]
    [InlineData("@LeMondefr", null, "https://www.youtube.com/@LeMondefr")]
    [InlineData("https://www.youtube.com/@squeezie/videos", null, "https://www.youtube.com/@squeezie")]
    [InlineData("LeMondefr", null, "https://www.youtube.com/@LeMondefr")]
    public void Saisie(string input, string? id, string? page)
    {
        var (gotId, gotPage) = YouTubeApi.Classify(input);
        Assert.Equal(id, gotId);
        Assert.Equal(page, gotPage);
    }

    [Theory]
    [InlineData("")]
    [InlineData("https://evil.com/@x")]
    [InlineData("a b")]
    public void Saisie_Refusee(string input) => Assert.Equal((null, null), YouTubeApi.Classify(input));

    [Fact]
    public void Fusion_PlusRecentesDAbord()
    {
        var a = YouTubeApi.ParseFeed(Feed);
        var merged = YouTubeApi.Merge(new[] { a, a.Take(1).ToList() }, 3);
        Assert.Equal(new[] { "EP9AyuO91Qc", "AAAAAAAAAAA" }, merged.Select(v => v.Id)); // doublons retires
    }
}

public class YouTubeGridTests
{
    private const string Feed = """
<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns:yt="http://www.youtube.com/xml/schemas/2015" xmlns:media="http://search.yahoo.com/mrss/" xmlns="http://www.w3.org/2005/Atom">
 <entry>
  <yt:videoId>6C-xmYnZ_Rc</yt:videoId>
  <yt:channelId>UCX6OQ3DkcsbYNE6H8uQQuVA</yt:channelId>
  <title>Vidéo normale</title>
  <link rel="alternate" href="https://www.youtube.com/watch?v=6C-xmYnZ_Rc"/>
  <author><name>MrBeast</name></author>
  <published>2026-12-01T10:00:00+00:00</published>
  <media:group><media:community><media:statistics views="51232900"/></media:community></media:group>
 </entry>
 <entry>
  <yt:videoId>K1hX54cdhA8</yt:videoId>
  <yt:channelId>UCX6OQ3DkcsbYNE6H8uQQuVA</yt:channelId>
  <title>Un Short</title>
  <link rel="alternate" href="https://www.youtube.com/shorts/K1hX54cdhA8"/>
  <author><name>MrBeast</name></author>
  <published>2026-12-01T12:00:00+00:00</published>
 </entry>
</feed>
""";

    [Fact]
    public void ParseFeed_VuesChaineEtShort()
    {
        var v = YouTubeApi.ParseFeed(Feed);
        Assert.Equal(51232900, v[0].Views);
        Assert.Equal("UCX6OQ3DkcsbYNE6H8uQQuVA", v[0].ChannelId);
        Assert.False(v[0].IsShort);
        Assert.True(v[1].IsShort);
        Assert.Equal(0, v[1].Views); // pas de statistiques : 0, sans erreur
    }

    [Fact]
    public void Fusion_RetireLesShorts() =>
        Assert.Equal(new[] { "6C-xmYnZ_Rc" }, YouTubeApi.Merge(new[] { YouTubeApi.ParseFeed(Feed) }, 8).Select(x => x.Id));

    [Fact]
    public void PhotoDeChaine_DansLaPage() =>
        Assert.Equal("https://yt3.googleusercontent.com/abc=s900", YouTubeApi.AvatarFromPage("""<meta property="og:image" content="https://yt3.googleusercontent.com/abc=s900">"""));

    [Theory]
    [InlineData("""<meta property="og:image" content="https://evil.com/x.png">""")] // seulement les images de YouTube
    [InlineData("<html></html>")]
    public void PhotoDeChaine_Refusee(string html) => Assert.Null(YouTubeApi.AvatarFromPage(html));

    [Theory]
    [InlineData(20, "20 vues")]
    [InlineData(1, "1 vue")]
    [InlineData(91_400, "91 k vues")]
    [InlineData(5_200, "5,2 k vues")]
    [InlineData(484_000_000, "484 M vues")]
    [InlineData(1_250_000, "1,3 M vues")]
    public void Vues(long n, string expected) => Assert.Equal(expected, YouTubeApi.FormatViews(n));

    [Theory]
    [InlineData(150, 1)]
    [InlineData(500, 2)]
    [InlineData(700, 3)]
    [InlineData(2000, 4)]
    public void Colonnes_SelonLaLargeur(double width, int expected) => Assert.Equal(expected, YouTubeApi.Columns(width));
}

public class YouTubeModesTests
{
    private static readonly DateTimeOffset Now = new(2026, 12, 2, 18, 0, 0, TimeSpan.Zero);

    [Fact]
    public void Nouveau_DepuisLaDerniereVisite_EtMoinsDUneSemaine()
    {
        var seen = Now.AddHours(-5);
        Assert.True(YouTubeModes.IsNew(Now.AddHours(-1), seen, Now));
        Assert.False(YouTubeModes.IsNew(Now.AddHours(-6), seen, Now));      // deja vue
        Assert.False(YouTubeModes.IsNew(Now.AddDays(-8), Now.AddDays(-30), Now)); // trop vieille
        Assert.False(YouTubeModes.IsNew(Now.AddHours(-1), null, Now));     // premiere visite : rien n'est « nouveau »
    }

    [Fact]
    public void Filtre_ParChaine_EtTri()
    {
        var videos = new[]
        {
            new YouTubeVideo("a", "A", "Chaine A", Now.AddDays(-1)) { ChannelId = "UC1" },
            new YouTubeVideo("b", "B", "Chaine B", Now.AddDays(-2)) { ChannelId = "UC2" },
            new YouTubeVideo("c", "C", "Chaine A", Now.AddDays(-3)) { ChannelId = "UC1" },
        };
        Assert.Equal(new[] { "a", "c" }, YouTubeModes.Select(videos, "UC1", false, 10).Select(v => v.Id));
        Assert.Equal(new[] { "c", "b", "a" }, YouTubeModes.Select(videos, null, true, 10).Select(v => v.Id));
        Assert.Single(YouTubeModes.Select(videos, null, false, 1));
    }

    [Fact]
    public void Automatique_SelonLaForme()
    {
        Assert.Equal("list", YouTubeModes.Resolve(null, Hub.Core.WidgetShape.Of(180, 300)));
        Assert.Equal("carousel", YouTubeModes.Resolve("auto", Hub.Core.WidgetShape.Of(900, 250)));
        Assert.Equal("featured", YouTubeModes.Resolve("auto", Hub.Core.WidgetShape.Of(600, 900)));
        Assert.Equal("bento", YouTubeModes.Resolve("auto", Hub.Core.WidgetShape.Of(1000, 600)));
        Assert.Equal("grid", YouTubeModes.Resolve("grid", Hub.Core.WidgetShape.Of(180, 300)));
    }
}
