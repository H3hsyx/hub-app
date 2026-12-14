using Hub.Core;

namespace Hub.Tests.Personnalisation;

public class LayoutOpsTests
{
    private static WidgetInstance Make(string type = "clock", double x = 0.1) => new()
    {
        Type = type, X = x, Y = 0.1, W = 0.2, H = 0.2,
        Options = { ["format"] = "12h" },
        Style = { Background = "#3FA9F5" },
        TextStyles = { ["time"] = new TextStyle { Size = 40 } },
    };

    [Fact]
    public void Duplicate_CopieIndependante()
    {
        var src = Make();
        var layout = new HubLayout { Widgets = { src } };
        var copy = LayoutOps.Duplicate(layout, src);
        Assert.NotEqual(src.Id, copy.Id);
        copy.Options["format"] = "24h";
        copy.Style.Background = "#000000";
        copy.TextStyles["time"].Size = 10;
        copy.TextStyles["date"] = new TextStyle();
        Assert.Equal("12h", src.Options["format"]);
        Assert.Equal("#3FA9F5", src.Style.Background);
        Assert.Equal(40, src.TextStyles["time"].Size);
        Assert.False(src.TextStyles.ContainsKey("date"));
        Assert.Equal(src.Type, copy.Type);
    }

    [Fact]
    public void Duplicate_DecaleeEtDansLEcran()
    {
        var src = Make(x: 0.79);
        var copy = LayoutOps.Duplicate(new HubLayout { Widgets = { src } }, src);
        Assert.InRange(copy.X, 0, 1 - copy.W);
        Assert.Equal(0.12, copy.Y, 9);
    }

    [Fact]
    public void Duplicate_EnFinDeListe()
    {
        var a = Make();
        var b = Make("notes");
        var layout = new HubLayout { Widgets = { a, b } };
        var copy = LayoutOps.Duplicate(layout, a);
        Assert.Same(copy, layout.Widgets[^1]);
        Assert.Equal(3, layout.Widgets.Count);
    }

    [Fact]
    public void BringToFront_EnFinDeListe()
    {
        var (a, b, c) = (Make(), Make(), Make());
        var layout = new HubLayout { Widgets = { a, b, c } };
        LayoutOps.BringToFront(layout, a);
        Assert.Equal(new[] { b, c, a }, layout.Widgets);
    }
}
