using System.Diagnostics;
using System.IO;
using Hub.Core;
using Hub.Interop;

namespace Hub.Tests;

/// <summary>
/// Test reel contre les releases publiees (reseau) : un hub 1.0.1 detecte la derniere version, la telecharge,
/// verifie son empreinte et remplace son fichier. Rien n'est lance. Desactive par defaut (reseau, ~80 Mo) :
/// HUB_LIVE_UPDATE=1 pour le lancer.
/// </summary>
public class UpdaterLiveTests(Xunit.Abstractions.ITestOutputHelper o)
{
    private static bool Enabled => Environment.GetEnvironmentVariable("HUB_LIVE_UPDATE") == "1";

    [Fact]
    public async Task MiseAJour_Reelle_DepuisLaVersion101()
    {
        if (!Enabled) return;
        var info = await Updater.CheckAsync(new Version(1, 0, 1));
        Assert.NotNull(info);
        o.WriteLine($"version proposee : {info!.Version}, notes : {info.Notes}");

        var dir = Directory.CreateTempSubdirectory("hub-maj-").FullName;
        var exe = Path.Combine(dir, "Hub.exe");
        File.WriteAllText(exe, "ancienne version"); // le hub installe chez un ami
        var (ok, error) = await Updater.InstallAsync(info, exe, launch: false);
        Assert.True(ok, error);

        var installed = FileVersionInfo.GetVersionInfo(exe).FileVersion;
        o.WriteLine($"fichier remplace : version {installed}, {new FileInfo(exe).Length / 1e6:0} Mo ; ancien garde en {Path.GetFileName(exe)}.old");
        Assert.Equal(info.Version.ToString(3) + ".0", installed);
        Assert.Equal("ancienne version", File.ReadAllText(exe + ".old"));
        Directory.Delete(dir, true);
    }

    [Fact]
    public async Task FichierAltere_Refuse_RienNeChange()
    {
        if (!Enabled) return;
        var real = (await Updater.CheckAsync(new Version(1, 0, 1)))!;
        // meme .exe, mais l'empreinte annoncee est celle d'une autre version : le fichier recu « ne correspond pas »
        var other = real with { ShaUrl = "https://github.com/H3hsyx/hub-app/releases/download/v1.0.0/Hub.exe.sha256" };
        var dir = Directory.CreateTempSubdirectory("hub-maj-").FullName;
        var exe = Path.Combine(dir, "Hub.exe");
        File.WriteAllText(exe, "ancienne version");
        var (ok, error) = await Updater.InstallAsync(other, exe, launch: false);
        o.WriteLine($"refus : {error}");
        Assert.False(ok);
        Assert.Equal("ancienne version", File.ReadAllText(exe)); // l'ancien hub est intact
        Assert.False(File.Exists(exe + ".old"));
        Directory.Delete(dir, true);
    }

    [Fact]
    public async Task Depuis102_La103EstProposee()
    {
        if (!Enabled) return;
        var info = await Updater.CheckAsync(new Version(1, 0, 2));
        o.WriteLine($"hub 1.0.2 -> propose : {info?.Version.ToString() ?? "rien"}");
        Assert.NotNull(info);
    }
}
