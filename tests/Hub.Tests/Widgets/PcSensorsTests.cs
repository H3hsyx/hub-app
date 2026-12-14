using Hub.Widgets;

namespace Hub.Tests.Widgets;

// lit les vrais capteurs de la machine : verifie seulement des valeurs plausibles
public class PcSensorsTests
{
    [Fact]
    public void Capteurs_ValeursPlausibles()
    {
        using var s = new PcSensors();
        var (ram, used, total) = PcSensors.Memory();
        Assert.InRange(ram, 1, 100);
        Assert.True(used > 0 && used <= total);
        Assert.InRange(PcSensors.Disk(@"C:\").percent, 1, 100);
        Assert.True(PcSensors.Disk(@"C:\").freeGb > 0);
        Assert.Equal(0, PcSensors.Disk(@"Q:\").percent);
        Thread.Sleep(1100); // les debits et la carte graphique demandent deux releves
        s.Collect();
        if (s.TemperatureC() is { } c) Assert.InRange(c, 1, 120);
        if (s.GpuPercent() is { } g) Assert.InRange(g, 0, 100);
        if (s.Network() is { } n) Assert.True(n.down >= 0 && n.up >= 0);
        var t = PcSensors.SystemTimes();
        Assert.True(t.kernel >= t.idle && t.kernel > 0);
    }
}
