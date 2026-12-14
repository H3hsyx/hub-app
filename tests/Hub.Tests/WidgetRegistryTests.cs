using System.Windows;
using Hub.Core;

namespace Hub.Tests;

public class WidgetRegistryTests
{
    private sealed class FakeWidget : IWidget
    {
        public FrameworkElement View => null!;
        public void Resume() { }
        public void Pause() { }
        public FrameworkElement? CreateSettingsView() => null;
        public void ApplyOptions() { }
    }

    [Fact]
    public void Create_TypeInconnu_RetourneNull()
    {
        var reg = new WidgetRegistry();
        Assert.Null(reg.Create(new WidgetInstance { Type = "inconnu" }));
    }

    [Fact]
    public void Factory_PasAppeleeAvantCreate()
    {
        var calls = 0;
        var reg = new WidgetRegistry();
        reg.Register(new WidgetType("fake", "Faux", .1, .1, _ => { calls++; return new FakeWidget(); }));
        Assert.Equal(0, calls);

        Assert.NotNull(reg.Create(new WidgetInstance { Type = "fake" }));
        Assert.Equal(1, calls);
    }

    [Fact]
    public void All_OrdreEnregistrement()
    {
        var reg = new WidgetRegistry();
        reg.Register(new WidgetType("b", "B", .1, .1, _ => new FakeWidget()));
        reg.Register(new WidgetType("a", "A", .1, .1, _ => new FakeWidget()));
        Assert.Equal(new[] { "b", "a" }, reg.All.Select(t => t.Id));
    }
}
