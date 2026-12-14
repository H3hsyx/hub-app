using Hub.Widgets;

namespace Hub.Tests.Widgets;

public class SystemTests
{
    [Theory]
    [InlineData(0, "0 o/s")]
    [InlineData(512, "512 o/s")]
    [InlineData(358_400, "350 Ko/s")]
    [InlineData(1_258_291, "1,2 Mo/s")]
    [InlineData(-5, "0 o/s")]
    public void Debit(double bytesPerSecond, string expected) => Assert.Equal(expected, SystemMath.Rate(bytesPerSecond));

    [Fact]
    public void Debit_EntreDeuxReleves() => Assert.Equal(1000, SystemMath.PerSecond(5000, 7000, TimeSpan.FromSeconds(2)));

    [Fact]
    public void Debit_CompteurRemisAZero_Zero() => Assert.Equal(0, SystemMath.PerSecond(7000, 100, TimeSpan.FromSeconds(1))); // carte reseau reconnectee

    [Fact]
    public void Debit_IntervalleNul_Zero() => Assert.Equal(0, SystemMath.PerSecond(0, 100, TimeSpan.Zero));

    [Fact]
    public void Volume_LectureReelle_NePlantePas() => Hub.Tests.Personnalisation.Sta.Run(() =>
    {
        using var audio = new AudioEndpoint();
        if (audio.Volume is { } v) Assert.InRange(v, 0, 1); // pas de sortie audio : null, sans erreur
        _ = audio.DeviceName;
        _ = audio.Muted;
    });
}
