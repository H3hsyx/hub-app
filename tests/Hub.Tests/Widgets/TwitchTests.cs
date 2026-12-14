using Hub.Core;
using Hub.Widgets;

namespace Hub.Tests.Widgets;

public class TwitchTests
{
    [Fact]
    public void ParseToken() =>
        Assert.Equal(("abc123", 5000), TwitchApi.ParseToken("""{"access_token":"abc123","expires_in":5000,"token_type":"bearer"}"""));

    [Theory]
    [InlineData("{}")]
    [InlineData("pas du json")]
    public void ParseToken_Invalide(string json) => Assert.Null(TwitchApi.ParseToken(json));

    [Fact]
    public void ParseStreams()
    {
        var s = TwitchApi.ParseStreams("""{"data":[{"user_login":"zerator","user_name":"ZeratoR","game_name":"Minecraft","title":"ZEvent","viewer_count":12345,"thumbnail_url":"https://x/live_user_zerator-{width}x{height}.jpg"}]}""");
        var z = Assert.Single(s);
        Assert.Equal("zerator", z.Login);
        Assert.Equal("ZeratoR", z.Name);
        Assert.Equal("Minecraft", z.Game);
        Assert.Equal("ZEvent", z.Title);
        Assert.Equal(12345, z.Viewers);
        Assert.Equal("https://x/live_user_zerator-320x180.jpg", z.Thumbnail);
    }

    [Theory]
    [InlineData("{}")]
    [InlineData("""{"data":null}""")]
    [InlineData("nope")]
    public void ParseStreams_Invalide_Vide(string json) => Assert.Empty(TwitchApi.ParseStreams(json));

    [Theory]
    [InlineData("zerator", "zerator")]
    [InlineData("  ZeratoR ", "zerator")]
    [InlineData("https://www.twitch.tv/Squeezie", "squeezie")]
    [InlineData("twitch.tv/gotaga/videos", "gotaga")]
    public void Login(string input, string expected) => Assert.Equal(expected, TwitchApi.Login(input));

    [Theory]
    [InlineData("")]
    [InlineData("ab")]
    [InlineData("nom avec espace")]
    [InlineData("https://evil.com/zerator")]
    public void Login_Refuse(string input) => Assert.Null(TwitchApi.Login(input));

    [Theory]
    [InlineData(999, "999")]
    [InlineData(1234, "1,2 k")]
    [InlineData(25400, "25,4 k")]
    [InlineData(1500000, "1,5 M")]
    public void Spectateurs(int n, string expected) => Assert.Equal(expected, TwitchApi.Viewers(n));

    [Fact]
    public void Secret_ChiffreEtRelu()
    {
        var stored = Secret.Protect("mon-secret");
        Assert.DoesNotContain("mon-secret", stored);
        Assert.Equal("mon-secret", Secret.Unprotect(stored));
        Assert.Equal("", Secret.Unprotect("dpapi:abimé"));
        Assert.Equal("", Secret.Unprotect(null));
    }
}

public class TwitchGridTests
{
    [Fact]
    public void ParseUsers_PhotosParChaine()
    {
        var u = TwitchApi.ParseUsers("""{"data":[{"login":"zerator","display_name":"ZeratoR","profile_image_url":"https://static-cdn.jtvnw.net/jtv_user_pictures/z.png"}]}""");
        Assert.Equal("https://static-cdn.jtvnw.net/jtv_user_pictures/z.png", u["zerator"]);
    }

    [Theory]
    [InlineData("""{"data":[{"login":"x","profile_image_url":"https://evil.com/a.png"}]}""")] // seulement les images de Twitch
    [InlineData("{}")]
    [InlineData("nope")]
    public void ParseUsers_Refuse(string json) => Assert.Empty(TwitchApi.ParseUsers(json));
}

public class TwitchLayoutTests
{
    [Fact]
    public void Presentation_SelonLaForme()
    {
        Assert.Equal("list", TwitchLayout.Resolve(Hub.Core.WidgetShape.Of(180, 300)));
        Assert.Equal("banner", TwitchLayout.Resolve(Hub.Core.WidgetShape.Of(1000, 260)));
        Assert.Equal("center", TwitchLayout.Resolve(Hub.Core.WidgetShape.Of(480, 600)));
        Assert.Equal("center", TwitchLayout.Resolve(null));
    }

    [Theory]
    [InlineData(0, 1, 3, 1)]
    [InlineData(2, 1, 3, 0)]   // apres le dernier : retour au premier
    [InlineData(0, -1, 3, 2)]
    [InlineData(0, 1, 0, 0)]
    public void Carrousel_EnBoucle(int index, int delta, int count, int expected) => Assert.Equal(expected, TwitchLayout.Cycle(index, delta, count));
}
