using Hub.Core;
using Hub.Widgets;
using Hub.Windows;

namespace Hub.Tests.Personnalisation;

public class GlassDefaultTests
{
    [Fact]
    public void VerreLiquide_ParDefautSurTousLesWidgets() => Sta.Run(() =>
    {
        foreach (var type in WidgetCatalog.All)
        {
            var inst = new WidgetInstance { Type = type.Id };
            var host = new WidgetHost(inst, type.Factory(inst));
            Assert.True(host.UsesLiquidGlass, type.Id);
            (host.Widget as IDisposable)?.Dispose();
        }
    });

    [Fact]
    public void VerreLiquide_DesactiveALaMain_ResteDesactive() => Sta.Run(() =>
    {
        var type = WidgetCatalog.All.First(t => t.Id == "clock");
        var inst = new WidgetInstance { Type = "clock", Style = { LiquidGlass = false } };
        Assert.False(new WidgetHost(inst, type.Factory(inst)).UsesLiquidGlass);
    });
}
