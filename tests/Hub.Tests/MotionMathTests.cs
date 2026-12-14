using System.Windows;
using Hub.Core;

namespace Hub.Tests;

public class MotionMathTests
{
    [Fact]
    public void Apparition_DansLOrdreDeLecture_EtPlafonnee()
    {
        var cards = new[] { new Rect(800, 20, 100, 100), new Rect(20, 30, 100, 100), new Rect(20, 400, 100, 100) };
        Assert.Equal(new[] { 35.0, 0, 70 }, MotionMath.Stagger(cards));          // meme ligne : de gauche a droite, puis la suivante
        var many = Enumerable.Range(0, 30).Select(i => new Rect(i * 10, 0, 5, 5)).ToList();
        Assert.All(MotionMath.Stagger(many), d => Assert.True(d <= 280));        // jamais plus de 0,28 s d'attente
    }

    [Fact]
    public void Parallaxe_OpposeeALaSouris_EtLimitee()
    {
        var screen = new Size(1000, 500);
        Assert.Equal(new Vector(0, 0), MotionMath.Parallax(new Point(500, 250), screen));
        Assert.Equal(new Vector(-3, -3), MotionMath.Parallax(new Point(1000, 500), screen));
        Assert.Equal(new Vector(3, 3), MotionMath.Parallax(new Point(-500, -500), screen)); // hors ecran : borne
        Assert.Equal(new Vector(), MotionMath.Parallax(new Point(1, 1), new Size(0, 0)));
    }
}
