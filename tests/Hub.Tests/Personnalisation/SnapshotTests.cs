using System.Text.Json;
using Hub.Core;

namespace Hub.Tests.Personnalisation;

public class SnapshotTests
{
    private static WidgetInstance Make() => new()
    {
        Type = "weather",
        Style = { Background = "#FFFFFF", Opacity = 0.08, CornerRadius = 18, Border = true, Shadow = false },
        Options = { ["city"] = "Brest", ["lat"] = "48.4" },
        TextStyles = { ["temp"] = new TextStyle { Size = 40, Bold = true } },
    };

    private static string Json(WidgetInstance w) => JsonSerializer.Serialize(w);

    [Fact]
    public void Snapshot_RestoreExact()
    {
        var w = Make();
        var before = Json(w);
        var snap = WidgetSnapshot.Take(w);

        w.Style.Background = "#000000";
        w.Style.Shadow = true;
        w.Style.CornerRadius = 2;
        w.Options["city"] = "Paris";
        w.Options.Remove("lat");
        w.Options["nouveau"] = "x";
        w.TextStyles["temp"].Size = 10;
        w.TextStyles["city"] = new TextStyle { Color = "#FF0000" };

        snap.Restore(w);
        Assert.Equal(before, Json(w));
    }

    [Fact]
    public void Snapshot_Profond()
    {
        var w = Make();
        var snap = WidgetSnapshot.Take(w);
        w.TextStyles["temp"].Size = 10;
        snap.Restore(w);
        Assert.Equal(40, w.TextStyles["temp"].Size);
    }
}
