using System.IO;
using System.Windows;
using System.Windows.Controls;
using Hub.Core;
using Hub.Tests.Personnalisation;
using Hub.Widgets;
using Hub.Windows;

namespace Hub.Tests;

public class ScreenTests
{
    [Fact]
    public void CanvasDuHubSuitLeViewportSansAgrandirLesCartes()
    {
        Sta.Run(() =>
        {
            var registry = new WidgetRegistry();
            registry.Register(new WidgetType("clock", "Horloge", 0.2, 0.14, w => new ClockWidget(w)));
            var hub = new HubWindow(new LayoutStore(Path.Combine(Path.GetTempPath(), $"Hub-{Guid.NewGuid():N}.json")), registry);
            try
            {
                var root = Assert.IsType<Grid>(hub.Content);
                var stage = Assert.Single(root.Children.OfType<Grid>());
                var canvas = stage.Children.OfType<Canvas>().First(c => c.Children.OfType<WidgetHost>().Any()); // l autre Canvas : lignes guides du mode edition
                var host = Assert.Single(canvas.Children.OfType<WidgetHost>());
                foreach (var size in new[] { new Size(1920, 1080), new Size(2560, 1440), new Size(3840, 2160) })
                {
                    root.Measure(size);
                    root.Arrange(new Rect(size));
                    root.UpdateLayout();
                    Assert.Equal(size, canvas.RenderSize);
                    Assert.Equal(307.2, host.Width, 6);
                    Assert.Equal((size.Width - host.Width) / 2, Canvas.GetLeft(host), 6);
                }
            }
            finally { hub.Quit(); }
        });
    }

    [Fact]
    public void BoutonFermer_SurLEcranDuHub_PositionDansLeHub()
    {
        var r = ScreenMath.ToLogical(new Rect(-2460, 1400, 40, 40), new Rect(-2560, 0, 2560, 1440), new DpiScale(1.25, 1.25));
        Assert.NotNull(r);
        Assert.Equal(new Rect(80, 1120, 32, 32), r!.Value);
    }

    [Fact]
    public void BoutonFermer_SurUnAutreEcran_Null() =>
        Assert.Null(ScreenMath.ToLogical(new Rect(100, 1400, 32, 32), new Rect(-1920, 0, 1920, 1080), new DpiScale(1, 1)));
}
