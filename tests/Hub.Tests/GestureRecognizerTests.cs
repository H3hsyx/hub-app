using System.Windows;
using Hub.Core;

namespace Hub.Tests;

public class GestureRecognizerTests
{
    private static GestureResult Swipe(double scale, Point from, Point to, int durationMs)
    {
        var r = new GestureRecognizer(scale);
        r.Press(from, 1000);
        return r.Release(to, 1000 + durationMs);
    }

    [Fact] public void GlisseDroiteRapide_Geste() => Assert.Equal(GestureResult.Gesture, Swipe(1, new(100, 500), new(300, 520), 200));
    [Fact] public void GlisseGaucheRapide_Geste() => Assert.Equal(GestureResult.Gesture, Swipe(1, new(500, 500), new(300, 490), 200));
    [Fact] public void ClicSimple_Replay() => Assert.Equal(GestureResult.Replay, Swipe(1, new(100, 500), new(101, 500), 80));
    [Fact] public void TropCourt_Replay() => Assert.Equal(GestureResult.Replay, Swipe(1, new(100, 500), new(200, 500), 150));
    [Fact] public void TropLent_Replay() => Assert.Equal(GestureResult.Replay, Swipe(1, new(100, 500), new(400, 500), 900));
    [Fact] public void TropVertical_Replay() => Assert.Equal(GestureResult.Replay, Swipe(1, new(100, 500), new(300, 650), 200));

    [Fact]
    public void ApercuSuitLaDistanceDansLesDeuxSens()
    {
        Point start = new(400, 500);
        Assert.Equal(0, GestureRecognizer.PreviewProgress(start, start, 1));
        Assert.Equal(0, GestureRecognizer.PreviewProgress(start, new(405, 500), 1));
        Assert.Equal(0.5, GestureRecognizer.PreviewProgress(start, new(464, 500), 1));
        Assert.Equal(0.5, GestureRecognizer.PreviewProgress(start, new(336, 500), 1));
        Assert.Equal(1, GestureRecognizer.PreviewProgress(start, new(550, 500), 1));
        Assert.Equal(0, GestureRecognizer.PreviewProgress(start, new(550, 600), 1));
    }

    [Fact]
    public void RetourAuPointDeDepartAnnuleLeGeste()
    {
        Point start = new(400, 500);
        var r = new GestureRecognizer(1);
        r.Press(start, 1000);
        Assert.Equal(1, GestureRecognizer.PreviewProgress(start, new(520, 500), 1));
        Assert.Equal(0, GestureRecognizer.PreviewProgress(start, start, 1));
        Assert.Equal(GestureResult.Replay, r.Release(start, 2500, requireQuick: false));
    }

    [Fact]
    public void RelachementApresUneLonguePressionAuSeuil_OuvreLeHub()
    {
        var r = new GestureRecognizer(1.25);
        r.Press(new(400, 500), 1000);
        Assert.Equal(GestureResult.Gesture, r.Release(new(550, 500), 2500, requireQuick: false));
    }

    [Fact]
    public void Zoom125_SeuilAgrandi()
    {
        Assert.Equal(GestureResult.Replay, Swipe(1.25, new(100, 500), new(240, 500), 200));
        Assert.Equal(GestureResult.Gesture, Swipe(1.25, new(100, 500), new(260, 500), 200));
    }

    [Fact]
    public void ReleaseSansPress_Replay() => Assert.Equal(GestureResult.Replay, new GestureRecognizer(1).Release(new(300, 500), 100));

    [Fact]
    public void CompteurQuiRepasseParZero_Geste()
    {
        // Environment.TickCount repasse en negatif apres ~24,9 jours : la duree doit rester juste
        var r = new GestureRecognizer(1);
        r.Press(new(100, 500), int.MaxValue - 50);
        Assert.Equal(GestureResult.Gesture, r.Release(new(300, 500), unchecked(int.MaxValue + 150)));
    }
}
