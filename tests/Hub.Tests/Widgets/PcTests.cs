using Hub.Widgets;

namespace Hub.Tests.Widgets;

public class PcTests
{
    [Fact]
    public void Cpu_Moitie() => Assert.Equal(50, PcMath.CpuPercent(1000, 2000, 500, 1050, 2100, 500), 6);

    [Fact]
    public void Cpu_ZeroIntervalle() => Assert.Equal(0, PcMath.CpuPercent(1000, 2000, 500, 1000, 2000, 500));

    [Fact]
    public void Cpu_Borne()
    {
        Assert.InRange(PcMath.CpuPercent(1000, 2000, 500, 900, 2100, 600), 0, 100);   // idle qui recule (incohérent)
        Assert.InRange(PcMath.CpuPercent(1000, 2000, 500, 1200, 2100, 500), 0, 100);  // idle > total
    }

    [Fact]
    public void Kelvin() => Assert.Equal(48, PcMath.KelvinToCelsius(321.15), 6);

    [Theory]
    [InlineData(null, "cpu,ram,gpu,temp,disk,net")]
    [InlineData("", "cpu,ram,gpu,temp,disk,net")]
    [InlineData("truc", "cpu,ram,gpu,temp,disk,net")]
    [InlineData("cpu,temp", "cpu,temp")]
    [InlineData(" RAM , disk ", "disk,ram")]
    public void ParseShown(string? s, string expected) =>
        Assert.Equal(expected.Split(',').OrderBy(x => x), PcMath.ParseShown(s).OrderBy(x => x));
}

public class PcTrendTests
{
    [Fact]
    public void Tendance_SeulementAvecAssezDeReleves()
    {
        Assert.Equal(0, PcMath.Trend(new double[] { 10, 90, 90 }, 3));                 // trop peu : pas de tendance inventee
        Assert.Equal(1, PcMath.Trend(new double[] { 10, 10, 10, 10, 40, 45, 50 }, 3));
        Assert.Equal(-1, PcMath.Trend(new double[] { 60, 60, 60, 60, 20, 20, 20 }, 3));
        Assert.Equal(0, PcMath.Trend(new double[] { 30, 31, 30, 29, 30, 31, 30 }, 3));
    }

    [Theory]
    [InlineData(500, "500", "o/s")]
    [InlineData(2_500, "3", "ko/s")]
    [InlineData(1_250_000, "1,3", "Mo/s")]
    [InlineData(25_000_000, "25", "Mo/s")]
    public void Debit(double bytes, string value, string unit) => Assert.Equal((value, unit), PcMath.Rate(bytes));
}
