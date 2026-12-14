using Hub.Widgets;

namespace Hub.Tests.Widgets;

public class SpotifyTests
{
    [Fact]
    public void Lrc_LignesTriees_TagsMultiples_EtLigneVide()
    {
        var lines = Lyrics.Parse("[ar:Young Thug]\n[00:12.50]Deuxième\n[00:05.00][01:00.00]Refrain\n[00:20.00]\n");
        Assert.Equal(new[] { 5.0, 12.5, 20.0, 60.0 }, lines.Select(l => l.At.TotalSeconds));
        Assert.Equal("Refrain", lines[0].Text);
        Assert.Equal("", lines[2].Text);
    }

    [Theory]
    [InlineData(1, -1)]
    [InlineData(5, 0)]
    [InlineData(13, 1)]
    [InlineData(99, 3)]
    public void IndexAt(double seconds, int expected)
    {
        var lines = Lyrics.Parse("[00:05.00]a\n[00:12.50]b\n[00:20.00]c\n[01:00.00]d");
        Assert.Equal(expected, Lyrics.IndexAt(lines, TimeSpan.FromSeconds(seconds)));
    }

    [Theory]
    [InlineData("Hot (Remix) [feat. Gunna and Travis Scott]", "Hot (Remix)")]
    [InlineData("Sky (ft. Someone)", "Sky")]
    [InlineData("SICKO MODE", "SICKO MODE")]
    public void TitreSansInvites(string title, string expected) => Assert.Equal(expected, Lyrics.CleanTitle(title));

    [Fact]
    public void Callback_LitCodeEtEtat_IgnoreLesAutresRequetes()
    {
        var q = SpotifyApi.ParseCallback("GET /callback?code=AQB%2Fx&state=abc HTTP/1.1")!;
        Assert.Equal("AQB/x", q["code"]);
        Assert.Equal("abc", q["state"]);
        Assert.Null(SpotifyApi.ParseCallback("GET /favicon.ico HTTP/1.1"));
    }

    [Fact]
    public void Pkce_ExempleDeLaNorme() => // RFC 7636, annexe B
        Assert.Equal("E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM", SpotifyApi.Challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"));

    [Fact]
    public void File_TitreArtistesEtPetitePochetteSpotify()
    {
        var json = """
        {"currently_playing":{"name":"Hot"},"queue":[
          {"name":"SICKO MODE","artists":[{"name":"Travis Scott"},{"name":"Drake"}],
           "album":{"images":[{"url":"https://i.scdn.co/big","width":640},{"url":"https://i.scdn.co/mid","width":300},{"url":"https://i.scdn.co/small","width":64}]}},
          {"name":"Piege","artists":[{"name":"X"}],"album":{"images":[{"url":"https://evil.example/x.png","width":64}]}}]}
        """;
        var q = SpotifyApi.ParseQueue(json);
        Assert.Equal(2, q.Count);
        Assert.Equal(new QueueItem("SICKO MODE", "Travis Scott, Drake", "https://i.scdn.co/small"), q[0]);
        Assert.Null(q[1].Cover); // image hors de Spotify ignoree
        Assert.Empty(SpotifyApi.ParseQueue("pas du json"));
    }

    [Theory]
    [InlineData("Spotify.exe", true)]
    [InlineData("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", true)]
    [InlineData("MSEdge", false)]
    [InlineData(null, false)]
    public void SeulementSpotify(string? app, bool expected) => Assert.Equal(expected, SpotifyWidget.IsSpotify(app));
}

public class SpotifyModesTests
{
    [Theory]
    [InlineData("lyrics", null, "lyrics")]
    [InlineData("inconnu", null, "vinyl")]   // valeur invalide : par defaut
    [InlineData(null, null, "vinyl")]
    public void ChoixExplicite(string? chosen, object? _, string expected) => Assert.Equal(expected, SpotifyModes.Resolve(chosen, null));

    [Fact]
    public void Automatique_SelonLaForme()
    {
        Assert.Equal("mini", SpotifyModes.Resolve("auto", Hub.Core.WidgetShape.Of(180, 120)));   // petit
        Assert.Equal("mini", SpotifyModes.Resolve("auto", Hub.Core.WidgetShape.Of(600, 150)));   // bandeau
        Assert.Equal("vinyl", SpotifyModes.Resolve("auto", Hub.Core.WidgetShape.Of(420, 600)));  // haut
    }
}
