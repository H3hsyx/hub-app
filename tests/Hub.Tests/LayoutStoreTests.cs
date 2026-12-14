using System.IO;
using Hub.Core;

namespace Hub.Tests;

public sealed class LayoutStoreTests : IDisposable
{
    private readonly string _dir = Path.Combine(Path.GetTempPath(), "HubTests", Guid.NewGuid().ToString());
    private string FilePath => Path.Combine(_dir, "layout.json");

    public void Dispose()
    {
        if (Directory.Exists(_dir)) Directory.Delete(_dir, true);
    }

    [Fact]
    public void Load_FichierAbsent_RetourneDefaut()
    {
        var layout = new LayoutStore(FilePath).Load();
        Assert.Single(layout.Widgets);
        Assert.Equal("clock", layout.Widgets[0].Type);
    }

    [Fact]
    public void SaveLoad_AllerRetour_ConserveTout()
    {
        var store = new LayoutStore(FilePath);
        var layout = new HubLayout
        {
            Widgets =
            {
                new WidgetInstance { Type = "clock", X = 0.1, Y = 0.2, W = 0.3, H = 0.4, Options = { ["format"] = "12h" } },
                new WidgetInstance { Type = "clock", X = 0.5, Y = 0.5, W = 0.2, H = 0.2, Style = { Background = "#FF0000", Opacity = 0.5 },
                                     Placement = new WidgetPlacement(0.25, 0.7, 300, 180) },
            },
            Settings = { BlurRadius = 70 },
        };
        store.Save(layout);

        var loaded = store.Load();

        Assert.Equal(2, loaded.Widgets.Count);
        Assert.Equal(layout.Widgets[0].Id, loaded.Widgets[0].Id);
        Assert.Equal("12h", loaded.Widgets[0].Options["format"]);
        Assert.Equal(0.3, loaded.Widgets[0].W);
        Assert.Null(loaded.Widgets[0].Placement);
        Assert.Equal(layout.Widgets[1].Placement, loaded.Widgets[1].Placement);
        Assert.Equal("#FF0000", loaded.Widgets[1].Style.Background);
        Assert.Equal(0.5, loaded.Widgets[1].Style.Opacity);
        Assert.Equal(70, loaded.Settings.BlurRadius);
    }

    [Fact]
    public void Load_FichierCorrompu_RetourneDefautEtGardeBak()
    {
        Directory.CreateDirectory(_dir);
        File.WriteAllText(FilePath, "{pas du json");

        var layout = new LayoutStore(FilePath).Load();

        Assert.Single(layout.Widgets);
        Assert.Equal("clock", layout.Widgets[0].Type);
        Assert.Equal("{pas du json", File.ReadAllText(FilePath + ".bak"));
    }

    [Fact]
    public void Save_CreeLeDossierSiAbsent()
    {
        new LayoutStore(FilePath).Save(HubLayout.Default());
        Assert.True(File.Exists(FilePath));
    }

    [Fact]
    public void Save_EchecEnCours_AncienFichierIntact()
    {
        var store = new LayoutStore(FilePath);
        var a = HubLayout.Default();
        store.Save(a);

        using (new FileStream(FilePath + ".tmp", FileMode.Create, FileAccess.Write, FileShare.None))
        {
            var b = new HubLayout { Widgets = { new WidgetInstance { Type = "other" } } };
            Assert.ThrowsAny<IOException>(() => store.Save(b));
        }

        var loaded = store.Load();
        Assert.Equal(a.Widgets[0].Id, loaded.Widgets[0].Id);
    }
}
