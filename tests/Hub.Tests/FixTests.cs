using System.IO;
using System.Windows;
using Hub.Core;
using Hub.Windows;

namespace Hub.Tests;

public sealed class FixTests : IDisposable
{
    private readonly string _dir = Path.Combine(Path.GetTempPath(), "HubTests", Guid.NewGuid().ToString());
    private string FilePath => Path.Combine(_dir, "layout.json");
    public void Dispose() { if (Directory.Exists(_dir)) Directory.Delete(_dir, true); }

    private HubLayout LoadJson(string json)
    {
        Directory.CreateDirectory(_dir);
        File.WriteAllText(FilePath, json);
        return new LayoutStore(FilePath).Load();
    }

    [Fact]
    public void Load_CollectionsNulles_Remplacees()
    {
        var l = LoadJson("""{"Widgets":null,"Settings":null}""");
        Assert.NotNull(l.Widgets);
        Assert.NotNull(l.Settings);
        Assert.Equal("Win+Alt+H", l.Settings.OpenHotkey);
    }

    [Fact]
    public void Load_ValeursInvalides_Corrigees()
    {
        var l = LoadJson("""{"Widgets":[{"Type":"clock","W":0.2,"H":0.2,"Style":{"Background":"blu","CornerRadius":-5},"Options":null},{"Type":"clock","Style":null}],"Settings":{"OpenHotkey":null}}""");
        Assert.Equal("#FFFFFF", l.Widgets[0].Style.Background);
        Assert.Equal(0, l.Widgets[0].Style.CornerRadius);
        Assert.NotNull(l.Widgets[0].Options);
        Assert.NotNull(l.Widgets[1].Style);
        Assert.Equal("", l.Settings.OpenHotkey);
    }

    [Fact]
    public void Load_ElementNul_Retire()
    {
        var l = LoadJson("""{"Widgets":[null,{"Type":"clock"}]}""");
        Assert.Single(l.Widgets);
    }

    [Fact]
    public void Load_FichierVerrouille_DefautSansEcraserEnsuite()
    {
        var store = new LayoutStore(FilePath);
        var mine = new HubLayout { Widgets = { new WidgetInstance { Type = "clock", X = 0.3 } } };
        store.Save(mine);
        var before = File.ReadAllText(FilePath);

        HubLayout loaded;
        using (new FileStream(FilePath, FileMode.Open, FileAccess.Read, FileShare.None))
            loaded = store.Load();

        Assert.False(store.TrySave(loaded)); // lecture ratee : on n'ecrase pas la vraie disposition
        Assert.Equal(before, File.ReadAllText(FilePath));
        Assert.False(File.Exists(FilePath + ".bak"));
    }

    [Fact]
    public void TrySave_Echec_RetourneFalseSansException()
    {
        var store = new LayoutStore(FilePath);
        store.Save(HubLayout.Default());
        using var lockTmp = new FileStream(FilePath + ".tmp", FileMode.Create, FileAccess.Write, FileShare.None);
        Assert.False(store.TrySave(HubLayout.Default()));
    }

    [Fact]
    public void ParseHotkey_Null_RetourneNull() => Assert.Null(TaskbarButton.ParseHotkey(null!));

    [Fact]
    public void ParseHotkey_Chiffre_ToucheChiffre() =>
        Assert.Equal((Hub.Interop.Native.MOD_WIN | Hub.Interop.Native.MOD_ALT, 0x31u), TaskbarButton.ParseHotkey("Win+Alt+1"));

    private static readonly Rect Screen = new(0, 0, 1920, 1080);

    [Theory]
    [InlineData(0, 0, 1920, 1080, "Chrome_WidgetWin_1", true)]   // video plein ecran, jeu sans bordure
    [InlineData(-8, -8, 1936, 1096, "UnityWndClass", true)]      // depasse un peu les bords
    [InlineData(0, 0, 1920, 1040, "Chrome_WidgetWin_1", false)]  // fenetre agrandie : la barre reste visible
    [InlineData(0, 0, 1920, 1080, "Progman", false)]             // le bureau couvre l'ecran mais n'est pas du plein ecran
    [InlineData(0, 0, 1920, 1080, "WorkerW", false)]
    public void IsFullscreen(double x, double y, double w, double h, string cls, bool expected) =>
        Assert.Equal(expected, TaskbarButton.IsFullscreen(new Rect(x, y, w, h), Screen, cls));
}

public sealed class OptionsNumberTests : IDisposable
{
    private readonly string _dir = Path.Combine(Path.GetTempPath(), "HubTests", Guid.NewGuid().ToString());
    public void Dispose() { if (Directory.Exists(_dir)) Directory.Delete(_dir, true); }

    [Fact]
    public void Load_OptionNombreOuBooleen_ConvertiEnTexte_SansPerdreLaDisposition()
    {
        Directory.CreateDirectory(_dir);
        var path = Path.Combine(_dir, "layout.json");
        File.WriteAllText(path, """{"Widgets":[{"Type":"timer","Options":{"minutes":5,"on":true,"x":null}},{"Type":"notes"}]}""");
        var l = new LayoutStore(path).Load();
        Assert.Equal(2, l.Widgets.Count);
        Assert.Equal("5", l.Widgets[0].Options["minutes"]);
        Assert.Equal("true", l.Widgets[0].Options["on"]);
        Assert.False(File.Exists(path + ".bak"));
    }
}

public class AutoStartTests
{
    [Fact]
    public void Commande_EntreGuillemets() =>
        Assert.Equal(@"""C:\Program Files\Hub\Hub.exe""", Hub.Interop.AutoStart.Command(@"C:\Program Files\Hub\Hub.exe"));
}

public class UninstallerTests
{
    [Fact]
    public void Commande_AttendLaFermeture_PuisEfface()
    {
        var cmd = Hub.Interop.Uninstaller.CleanupCommand(@"C:\Mes Programmes\Hub.exe", @"C:\Users\x\AppData\Roaming\Hub")!;
        Assert.StartsWith("/c ping -n 3 127.0.0.1 >nul & ", cmd); // laisse le hub se fermer avant d'effacer
        Assert.Contains(@"del /f /q ""C:\Mes Programmes\Hub.exe""", cmd);
        Assert.Contains(@"rmdir /s /q ""C:\Users\x\AppData\Roaming\Hub""", cmd);
    }

    [Fact]
    public void RienAEffacer_PasDeCommande() => Assert.Null(Hub.Interop.Uninstaller.CleanupCommand(null, null));
}
