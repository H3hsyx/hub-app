using Hub.Core;
using Hub.Widgets;

namespace Hub.Tests.Personnalisation;

public class WidgetPartsTests
{
    private static readonly Dictionary<string, string[]> Expected = new()
    {
        ["clock"] = new[] { "time", "date" },
        ["clockweather"] = new[] { "time", "date", "temp", "desc", "hours" },
        ["music"] = new[] { "title", "track", "artist", "times" },
        ["spotify"] = new[] { "title", "track", "artist", "times", "lyrics", "queue" },
        ["spotify-lyrics"] = new[] { "title", "track", "artist", "times", "lyrics", "queue" },
        ["youtube"] = new[] { "title", "video", "meta" },
        ["twitch"] = new[] { "title", "channel", "stream", "meta" },
        ["apps"] = new[] { "title", "name" },
        ["launcher"] = new[] { "title", "names" },
        ["sites"] = new[] { "title", "names" },
        ["notifications"] = new[] { "title", "meta", "head", "body" },
        ["pc"] = new[] { "title", "names", "values" },
        ["system"] = new[] { "title", "labels", "values" },
        ["weather"] = new[] { "title", "glyph", "temp", "desc", "city" },
        ["timer"] = new[] { "title", "time" },
        ["calendar"] = new[] { "month", "weekdays", "days" },
        ["notes"] = new[] { "title", "text" },
    };

    [Fact]
    public void ChaqueWidget_DeclareSesParties() => Sta.Run(() =>
    {
        foreach (var type in WidgetCatalog.All)
        {
            var widget = type.Factory(new WidgetInstance { Type = type.Id });
            Assert.True(widget.Parts != null, type.Id + " sans parties");
            Assert.Equal(Expected[type.Id], widget.Parts!.All.Select(p => p.Id));
            Assert.Equal(type.Id is "clock" or "timer" or "calendar", widget.Parts.Relative);
            (widget as IDisposable)?.Dispose();
        }
    });
}
