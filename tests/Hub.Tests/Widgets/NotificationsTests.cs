using Hub.Widgets;

namespace Hub.Tests.Widgets;

public class NotificationsTests
{
    private static readonly DateTimeOffset Now = new(2026, 12, 1, 18, 0, 0, TimeSpan.FromHours(1));

    [Theory]
    [InlineData(30, "à l'instant")]
    [InlineData(5 * 60, "il y a 5 min")]
    [InlineData(2 * 3600, "il y a 2 h")]
    [InlineData(30 * 3600, "hier")]
    [InlineData(3 * 86400, "il y a 3 j")]
    [InlineData(-60, "à l'instant")]
    public void Ago(int secondsAgo, string expected) =>
        Assert.Equal(expected, NotificationFormat.Ago(Now, Now.AddSeconds(-secondsAgo)));

    [Fact]
    public void Split_TitreEtCorps() =>
        Assert.Equal(("Tom", "on joue ? ce soir"), NotificationFormat.Split(new[] { "Tom", "on joue ?", "ce soir" }));

    [Fact]
    public void Split_Vide()
    {
        Assert.Equal(("Notification", ""), NotificationFormat.Split(Array.Empty<string>()));
        Assert.Equal(("Notification", ""), NotificationFormat.Split(new string?[] { null, " " }));
    }

    [Theory]
    [InlineData(null, 5)]
    [InlineData("abc", 5)]
    [InlineData("0", 5)]
    [InlineData("3", 3)]
    [InlineData("50", 20)]
    public void ParseCount(string? s, int expected) => Assert.Equal(expected, NotificationFormat.ParseCount(s));
}

public class NotificationFilterTests
{
    private static readonly DateTimeOffset T = DateTimeOffset.Now;
    private static readonly NotificationLine[] Lines =
    {
        new("Discord", "Tom", "on joue ?", T), new("Chrome", "Téléchargement", "", T), new("discord", "Léa", "salut", T),
    };

    [Fact]
    public void Filtre_InsensibleALaCasse() =>
        Assert.Equal(new[] { "Tom", "Léa" }, NotificationFormat.Filter(Lines, "DISCORD").Select(l => l.Title));

    [Theory]
    [InlineData(null)]
    [InlineData("")]
    [InlineData("  ")]
    public void SansFiltre_Tout(string? app) => Assert.Equal(3, NotificationFormat.Filter(Lines, app).Count());
}

public class NotificationGroupTests
{
    private static readonly DateTimeOffset T = new(2026, 12, 3, 10, 0, 0, TimeSpan.Zero);

    [Fact]
    public void Piles_ParAppli_ImportantesDAbord_PuisLaPlusRecente()
    {
        var lines = new[]
        {
            new NotificationLine("Discord", "a", "", T.AddMinutes(-1)),
            new NotificationLine("Outlook", "b", "", T.AddMinutes(-30)),
            new NotificationLine("Discord", "c", "", T.AddMinutes(-5)),
            new NotificationLine("Teams", "d", "", T.AddMinutes(-2)),
        };
        var groups = NotificationFormat.Group(lines, NotificationFormat.ParseApps("outlook"));
        Assert.Equal(new[] { "Outlook", "Discord", "Teams" }, groups.Select(g => g.App));
        Assert.True(groups[0].Important);
        Assert.Equal(new[] { "a", "c" }, groups[1].Items.Select(i => i.Title)); // la plus recente devant
    }

    [Fact]
    public void ApplisImportantes_Lecture()
    {
        var set = NotificationFormat.ParseApps(" Discord , ,Outlook");
        Assert.Equal(2, set.Count);
        Assert.Contains("discord", set);   // insensible a la casse
        Assert.Empty(NotificationFormat.ParseApps(null));
    }
}
