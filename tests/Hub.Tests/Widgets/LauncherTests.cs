using Hub.Widgets;

namespace Hub.Tests.Widgets;

public class LauncherTests
{
    private static readonly LaunchItem Spotify = new(true, "Spotify", @"C:\Users\x\AppData\Roaming\Spotify\Spotify.exe");
    private static readonly LaunchItem Discord = new(true, "Discord", "com.squirrel.Discord.Discord");
    private static readonly LaunchItem Exemple = new(false, "Exemple", "https://example.com/");

    [Fact]
    public void Recents_EnTete_SansDoublon_HuitAuPlus()
    {
        var r = LauncherLogic.AddRecent(new[] { "a", "b", "c" }, "b");
        Assert.Equal(new[] { "b", "a", "c" }, r);
        var many = Enumerable.Range(0, 20).Select(i => i.ToString()).ToList();
        Assert.Equal(LauncherLogic.MaxRecents, LauncherLogic.AddRecent(many, "x").Count);
    }

    [Fact]
    public void Favoris_Basculer_EtListeDansLOrdre()
    {
        var fav = LauncherLogic.Toggle(new[] { Exemple.Key }, Spotify.Key);
        Assert.Equal(new[] { Exemple.Key, Spotify.Key }, fav);
        Assert.Empty(LauncherLogic.Toggle(new[] { Spotify.Key }, Spotify.Key));
        Assert.Equal(new[] { Exemple, Spotify }, LauncherLogic.ByKeys(fav.Append("app:inconnue"), new[] { Spotify, Discord, Exemple }));
    }

    [Fact]
    public void Recherche_CommenceParDAbord()
    {
        var items = new[] { new LaunchItem(true, "Microsoft Edge", "MSEdge"), new LaunchItem(true, "Edge Cleaner", "x"), Spotify };
        Assert.Equal(new[] { "Edge Cleaner", "Microsoft Edge" }, LauncherLogic.Search(items, "edge").Select(i => i.Name));
        Assert.Empty(LauncherLogic.Search(items, "  "));
    }

    [Fact]
    public void NomsDeProcessus()
    {
        Assert.Contains("spotify", LauncherLogic.ProcessNames(Spotify.Target));
        Assert.Contains("discord", LauncherLogic.ProcessNames(Discord.Target));
    }

    [Fact]
    public void GlisserDeposer_Deplace()
    {
        Assert.Equal(new[] { "b", "c", "a" }, LauncherLogic.Move(new[] { "a", "b", "c" }, 0, 2));
        Assert.Equal(new[] { "a", "b" }, LauncherLogic.Move(new[] { "a", "b" }, 0, 5)); // hors limites : rien ne bouge
    }

    [Fact]
    public void ClesInvalides_ListeVide() => Assert.Empty(LauncherLogic.ParseKeys("pas du json"));
}
