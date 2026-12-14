using System.Windows;
using System.Windows.Media;
using System.Windows.Threading;
using Hub.Core;
using Hub.Widgets;
using Hub.Windows;

namespace Hub.Tests.Personnalisation;

[Collection("GlassTheme")] // depend des animations permises (etat global)
public class HubMotionTests
{
    private static void Wait(int ms)
    {
        var frame = new DispatcherFrame();
        var t = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(ms) };
        t.Tick += (_, _) => { t.Stop(); frame.Continue = false; };
        t.Start();
        Dispatcher.PushFrame(frame);
    }

    [Fact]
    public void Animations_FinissentALEtatNormal() => Sta.Run(() =>
    {
        if (!SystemParameters.ClientAreaAnimation) return; // Windows sans animations : rien a verifier
        GlassTheme.Apply(new HubSettings());
        var host = new WidgetHost(new WidgetInstance { Type = "clock" }, new ClockWidget(new WidgetInstance { Type = "clock" })) { Width = 200, Height = 120 };
        // fenetre hors ecran : sans affichage, WPF ne fait pas avancer les animations
        var window = new Window { Left = -20000, Top = -20000, Width = 300, Height = 200, ShowInTaskbar = false, WindowStyle = WindowStyle.None, ShowActivated = false, Content = host };
        window.Show();

        HubMotion.Appear(host, 120);
        Wait(60);
        Assert.Equal(0, host.Opacity);                 // invisible pendant son delai : pas de clignotement
        Assert.Equal(1, (double)host.GetAnimationBaseValue(UIElement.OpacityProperty)); // valeur de base jamais a 0
        Wait(700);
        Assert.Equal(1, host.Opacity);
        Assert.Equal(0, host.MotionOffset.Y, 3);
        Assert.Equal(1, host.MotionScale.ScaleX, 3);

        HubMotion.EditScale(host, true);
        Wait(400);
        Assert.Equal(0.975, host.MotionScale.ScaleX, 3);
        HubMotion.EditScale(host, false);
        Wait(400);
        Assert.Equal(1, host.MotionScale.ScaleX, 3);

        HubMotion.GlideFrom(host, new Point(0, 0), new Point(300, 100));
        Wait(600);
        Assert.Equal(0, host.MotionOffset.X, 3);       // la carte finit a sa vraie place

        var removed = false;
        HubMotion.Disappear(host, () => removed = true);
        Wait(400);
        Assert.True(removed);
        window.Close();
    });

    [Fact]
    public void SansAnimations_RienNeTraine() => Sta.Run(() =>
    {
        GlassTheme.Apply(new HubSettings { ReduceMotion = true });
        try
        {
            var host = new WidgetHost(new WidgetInstance { Type = "clock" }, new ClockWidget(new WidgetInstance { Type = "clock" }));
            HubMotion.Appear(host, 100);
            Assert.Equal(1, host.Opacity);
            var removed = false;
            HubMotion.Disappear(host, () => removed = true);
            Assert.True(removed);                      // retire tout de suite
            HubMotion.EditScale(host, true);
            Assert.Equal(0.975, host.MotionScale.ScaleX, 3);
        }
        finally { GlassTheme.Apply(new HubSettings()); }
    });
}
