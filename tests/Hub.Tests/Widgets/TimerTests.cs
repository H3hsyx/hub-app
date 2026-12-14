using Hub.Widgets;

namespace Hub.Tests.Widgets;

public class TimerTests
{
    private static readonly DateTime T0 = new(2026, 12, 1, 12, 0, 0);

    [Fact]
    public void Start_PuisRemaining()
    {
        var s = new TimerState { Duration = TimeSpan.FromMinutes(5) };
        s.Start(T0);
        Assert.Equal(TimeSpan.FromMinutes(4), s.Remaining(T0.AddMinutes(1)));
        Assert.False(s.IsDone(T0.AddMinutes(1)));
    }

    [Fact]
    public void Remaining_JamaisNegatif()
    {
        var s = new TimerState { Duration = TimeSpan.FromMinutes(5) };
        s.Start(T0);
        Assert.Equal(TimeSpan.Zero, s.Remaining(T0.AddMinutes(10)));
        Assert.True(s.IsDone(T0.AddMinutes(10)));
    }

    [Fact]
    public void Arrete_RemainingEgalDuree()
    {
        var s = new TimerState { Duration = TimeSpan.FromMinutes(5) };
        Assert.Equal(TimeSpan.FromMinutes(5), s.Remaining(T0));
        Assert.False(s.IsDone(T0));
        s.Start(T0);
        s.Stop();
        Assert.Null(s.EndsAt);
        Assert.Equal(TimeSpan.FromMinutes(5), s.Remaining(T0.AddMinutes(2)));
    }

    [Fact]
    public void AddMinute_EnMarche_Et_Arrete()
    {
        var s = new TimerState { Duration = TimeSpan.FromMinutes(5) };
        s.AddMinute(T0);
        Assert.Equal(TimeSpan.FromMinutes(6), s.Duration);
        s.Start(T0);
        s.AddMinute(T0);
        Assert.Equal(T0.AddMinutes(7), s.EndsAt);
    }

    [Fact]
    public void Format()
    {
        Assert.Equal("04:56", TimerState.Format(TimeSpan.FromSeconds(296)));
        Assert.Equal("1:02:03", TimerState.Format(TimeSpan.FromSeconds(3723)));
    }

    [Theory]
    [InlineData("abc", 5)]
    [InlineData("-3", 5)]
    [InlineData("0", 5)]
    [InlineData(null, 5)]
    [InlineData("25", 25)]
    [InlineData("100000", 1440)]
    public void ParseMinutes(string? s, int expected) => Assert.Equal(TimeSpan.FromMinutes(expected), TimerState.ParseMinutes(s));
}

public class TimerPauseTests
{
    private static readonly DateTime T0 = new(2026, 12, 1, 12, 0, 0);

    [Fact]
    public void Pause_GardeLeTempsRestant()
    {
        var s = new TimerState { Duration = TimeSpan.FromMinutes(5) };
        s.Start(T0);
        s.Pause(T0.AddMinutes(2));
        Assert.Null(s.EndsAt);
        Assert.Equal(TimeSpan.FromMinutes(3), s.Remaining(T0.AddMinutes(10)));
        s.Start(T0.AddMinutes(10));
        Assert.Equal(T0.AddMinutes(13), s.EndsAt);
    }

    [Fact]
    public void Stop_RemetLaDureeComplete()
    {
        var s = new TimerState { Duration = TimeSpan.FromMinutes(5) };
        s.Start(T0);
        s.Pause(T0.AddMinutes(2));
        s.Stop();
        Assert.Equal(TimeSpan.FromMinutes(5), s.Remaining(T0.AddMinutes(3)));
    }

    [Fact]
    public void AddMinute_EnPause_AjouteAuRestant()
    {
        var s = new TimerState { Duration = TimeSpan.FromMinutes(5) };
        s.Start(T0);
        s.Pause(T0.AddMinutes(2));
        s.AddMinute(T0.AddMinutes(2));
        Assert.Equal(TimeSpan.FromMinutes(4), s.Remaining(T0.AddMinutes(2)));
        Assert.Equal(TimeSpan.FromMinutes(5), s.Duration);
    }
}

public class TimerFractionTests
{
    private static readonly DateTime T0 = new(2026, 12, 2, 12, 0, 0);

    [Fact]
    public void Fraction_ArretePleine_PuisDiminue()
    {
        var s = new TimerState { Duration = TimeSpan.FromMinutes(4) };
        Assert.Equal(1, s.Fraction(T0));
        s.Start(T0);
        Assert.Equal(0.75, s.Fraction(T0.AddMinutes(1)), 6);
        Assert.Equal(0, s.Fraction(T0.AddMinutes(9)));
    }

    [Fact]
    public void Fraction_AvecMinutesAjoutees_JamaisAuDessusDeUn()
    {
        var s = new TimerState { Duration = TimeSpan.FromMinutes(1) };
        s.Start(T0);
        s.AddMinute(T0);
        Assert.Equal(1, s.Fraction(T0));
    }
}
