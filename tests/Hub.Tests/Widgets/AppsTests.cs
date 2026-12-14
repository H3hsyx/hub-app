using Hub.Widgets;

namespace Hub.Tests.Widgets;

public class AppsTests
{
    [Fact]
    public void AllerRetour()
    {
        var apps = new[] { new AppEntry("Discord", "com.squirrel.Discord.Discord"), new AppEntry("Paramètres", "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel") };
        Assert.Equal(apps, AppList.Parse(AppList.Serialize(apps)));
    }

    [Theory]
    [InlineData(null)]
    [InlineData("")]
    [InlineData("{")]
    [InlineData("[1,2]")]
    [InlineData("""[{"Name":null,"Id":null}]""")]
    [InlineData("""[{"Name":"","Id":"x"}]""")]
    public void Parse_Invalide_ListeVide(string? json) => Assert.Empty(AppList.Parse(json));

    [Fact]
    public void Launch_IdInexistant_RetourneFalse_SansException() =>
        Assert.False(ShellApps.Launch("Appli.Inexistante!xyz"));
}

public class AppsCarouselTests
{
    [Theory]
    [InlineData(0, 0, 7, 0)]
    [InlineData(1, 0, 7, 1)]
    [InlineData(6, 0, 7, -1)]   // la liste boucle : la derniere est a gauche de la premiere
    [InlineData(5, 0, 7, -2)]
    [InlineData(2, 6, 7, 3)]
    [InlineData(0, 2, 3, 1)]
    public void Offset(int i, int current, int n, int expected) => Assert.Equal(expected, AppList.Offset(i, current, n));

    [Fact]
    public void Wrap_NegatifEtDepassement()
    {
        Assert.Equal(6, AppList.Wrap(-1, 7));
        Assert.Equal(0, AppList.Wrap(7, 7));
        Assert.Equal(0, AppList.Wrap(3, 0));
    }
}
