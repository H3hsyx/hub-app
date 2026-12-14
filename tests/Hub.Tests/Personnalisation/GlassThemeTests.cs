using Hub.Core;
using Hub.Windows;

namespace Hub.Tests.Personnalisation;

[Collection("GlassTheme")] // etat global partage
public class GlassThemeTests
{
    [Fact]
    public void ReglagesParDefaut_GardentLaTeinteDOrigine()
    {
        GlassTheme.Apply(new HubSettings());
        Assert.Equal(1, GlassTheme.Opacity, 6);
        Assert.Equal(22, GlassTheme.Radius);
    }

    [Fact]
    public void ValeursHorsLimites_Bornees()
    {
        GlassTheme.Apply(new HubSettings { GlassOpacity = 5, GlassRefraction = -1, GlassCornerRadius = 999 });
        Assert.Equal(2, GlassTheme.Opacity, 6);
        Assert.Equal(0, GlassTheme.Refraction);
        Assert.Equal(40, GlassTheme.Radius);
        GlassTheme.Apply(new HubSettings());
    }

    [Fact]
    public void ReduireLesAnimations_CoupeLesAnimations()
    {
        GlassTheme.Apply(new HubSettings { ReduceMotion = true });
        Assert.False(GlassTheme.Animations);
        GlassTheme.Apply(new HubSettings());
    }

    [Theory]
    [InlineData("Economie", false, 0.0)]
    [InlineData("Equilibre", true, 0.6)]
    [InlineData("Ultra", true, 1.0)]
    public void NiveauxDeQualite(string quality, bool advanced, double refraction)
    {
        var s = new HubSettings { BlurRadius = 80 };
        GlassTheme.ApplyQuality(s, quality);
        Assert.Equal(advanced, s.AdvancedGraphics);
        Assert.Equal(refraction, s.GlassRefraction, 6);
        Assert.Equal(quality, s.Quality);
        if (quality == "Economie") Assert.True(s.BlurRadius <= 25);
    }
}
