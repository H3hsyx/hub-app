using Hub.Widgets;

namespace Hub.Tests.Widgets;

public class CalendarTests
{
    [Fact]
    public void Decembre2026_CommenceLundi30Novembre()
    {
        var g = CalendarMath.MonthGrid(2026, 12);
        Assert.Equal(new DateOnly(2026, 11, 30), g[0]);
        Assert.Equal(new DateOnly(2026, 12, 1), g[1]);
    }

    [Fact]
    public void Toujours42Jours()
    {
        var g = CalendarMath.MonthGrid(2027, 2); // fevrier 2027 commence un lundi
        Assert.Equal(42, g.Count);
        Assert.Equal(new DateOnly(2027, 2, 1), g[0]);
    }

    [Fact]
    public void JoursConsecutifs()
    {
        var g = CalendarMath.MonthGrid(2026, 3);
        for (var i = 1; i < g.Count; i++) Assert.Equal(g[i - 1].AddDays(1), g[i]);
    }
}
