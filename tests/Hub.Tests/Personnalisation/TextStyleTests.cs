using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using Hub.Core;
using Hub.Widgets;

namespace Hub.Tests.Personnalisation;

public sealed class TextStyleTests : IDisposable
{
    private static readonly TextDefaults D = new(14, FontWeights.Light, 0.8, Upper: false);
    private readonly string _dir = Path.Combine(Path.GetTempPath(), "HubTests", Guid.NewGuid().ToString());
    public void Dispose() { if (Directory.Exists(_dir)) Directory.Delete(_dir, true); }

    [Fact]
    public void Resolve_SansStyle_Defauts()
    {
        var r = TextStyleResolver.Resolve(D, null);
        Assert.Equal(14, r.Size);
        Assert.Equal(FontWeights.Light, r.Weight);
        Assert.Equal(0.8, r.Opacity);
        Assert.Equal("Segoe UI", r.Font.Source);
        Assert.Equal(Colors.White, r.Color);
        Assert.True(r.Visible);
        Assert.False(r.Upper);
    }

    [Fact]
    public void Resolve_Surcharges()
    {
        var r = TextStyleResolver.Resolve(D, new TextStyle { Font = "Consolas", Size = 40, Bold = true, Italic = true, Underline = true, Upper = true, Color = "#FF0000", Opacity = 0.5, Visible = false });
        Assert.Equal("Consolas", r.Font.Source);
        Assert.Equal(40, r.Size);
        Assert.Equal(FontWeights.Bold, r.Weight);
        Assert.Equal(FontStyles.Italic, r.Style);
        Assert.True(r.Underline);
        Assert.True(r.Upper);
        Assert.Equal(Color.FromRgb(255, 0, 0), r.Color);
        Assert.Equal(0.5, r.Opacity);
        Assert.False(r.Visible);
    }

    [Fact]
    public void Resolve_BoldFalse_Normal() => Assert.Equal(FontWeights.Normal, TextStyleResolver.Resolve(D, new TextStyle { Bold = false }).Weight);

    [Fact]
    public void Resolve_ValeursInvalides()
    {
        Assert.Equal(14, TextStyleResolver.Resolve(D, new TextStyle { Size = 500 }).Size);
        Assert.Equal(14, TextStyleResolver.Resolve(D, new TextStyle { Size = 2 }).Size);
        Assert.Equal(Colors.White, TextStyleResolver.Resolve(D, new TextStyle { Color = "bleu" }).Color);
        Assert.Equal(0.2, TextStyleResolver.Resolve(D, new TextStyle { Opacity = 0 }).Opacity);
        Assert.Equal("Segoe UI", TextStyleResolver.Resolve(D, new TextStyle { Font = "  " }).Font.Source);
    }

    private string Write(string json)
    {
        Directory.CreateDirectory(_dir);
        var p = Path.Combine(_dir, "layout.json");
        File.WriteAllText(p, json);
        return p;
    }

    [Fact]
    public void Load_TextStylesAbsentOuNull_Vide()
    {
        var l = new LayoutStore(Write("""{"Widgets":[{"Type":"clock","TextStyles":null},{"Type":"notes"},{"Type":"pc","TextStyles":{"x":null}}]}""")).Load();
        Assert.All(l.Widgets, w => Assert.Empty(w.TextStyles));
        Assert.True(l.Widgets[0].Style.Border);
        Assert.False(l.Widgets[0].Style.Shadow);
    }

    [Fact]
    public void Load_TextStylesConserves()
    {
        var store = new LayoutStore(Path.Combine(_dir, "layout.json"));
        var layout = new HubLayout { Widgets = { new WidgetInstance { Type = "weather", TextStyles = { ["temp"] = new TextStyle { Font = "Impact", Size = 60, Bold = true, Color = "#FFD54F" } } } } };
        store.Save(layout);
        var s = store.Load().Widgets[0].TextStyles["temp"];
        Assert.Equal("Impact", s.Font);
        Assert.Equal(60, s.Size);
        Assert.True(s.Bold);
        Assert.Equal("#FFD54F", s.Color);
        Assert.Null(s.Italic);
    }

    [Fact]
    public void TextParts_AttachPuisApplyAll() => Sta.Run(() =>
    {
        var w = new WidgetInstance();
        var parts = new TextParts(w);
        parts.Define("days", "Jours", new TextDefaults(12, FontWeights.Normal));
        var tb = new TextBlock();
        parts.Attach("days", tb);
        Assert.Equal(12, tb.FontSize);
        w.TextStyles["days"] = new TextStyle { Size = 30, Visible = false };
        parts.ApplyAll();
        Assert.Equal(30, tb.FontSize);
        Assert.Equal(Visibility.Collapsed, tb.Visibility);
        Assert.Equal(new[] { "days" }, parts.All.Select(p => p.Id));
    });

    [Fact]
    public void TextParts_Upper() => Sta.Run(() =>
    {
        var w = new WidgetInstance();
        var parts = new TextParts(w);
        parts.Define("city", "Ville", new TextDefaults(12, FontWeights.Normal));
        var tb = parts.Create("city");
        TextParts.SetText(tb, "Brest");
        Assert.Equal("Brest", tb.Text);
        w.TextStyles["city"] = new TextStyle { Upper = true };
        parts.ApplyAll();
        Assert.Equal("BREST", tb.Text);
        TextParts.SetText(tb, "Paris");
        Assert.Equal("PARIS", tb.Text);
        w.TextStyles.Clear();
        parts.ApplyAll();
        Assert.Equal("Paris", tb.Text);
    });
}
