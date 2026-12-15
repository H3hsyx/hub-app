using System.IO;
using System.Text.Json;
using Hub.Core;

namespace Hub.Tests;

/// <summary>
/// Migration vers Rust : le profil doit passer d'une version a l'autre sans rien perdre.
/// Les fichiers sont dans crates/hub-core/tests/fixtures (relus aussi par les tests Rust).
/// </summary>
public sealed class RustCompatTests : IDisposable
{
    private static readonly string Fixtures = Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "crates", "hub-core", "tests", "fixtures"));
    private readonly string _dir = Path.Combine(Path.GetTempPath(), "HubTests", Guid.NewGuid().ToString());
    public void Dispose() { if (Directory.Exists(_dir)) Directory.Delete(_dir, true); }

    private HubLayout Load(string name)
    {
        Directory.CreateDirectory(_dir);
        var p = Path.Combine(_dir, name);
        File.Copy(Path.Combine(Fixtures, name), p);
        return new LayoutStore(p).Load();
    }

    private string SaveText(HubLayout l)
    {
        Directory.CreateDirectory(_dir);
        var p = Path.Combine(_dir, "out.json");
        new LayoutStore(p).Save(l);
        return File.ReadAllText(p);
    }

    /// <summary>Le fichier de reference « ecrit par le C# » est bien exactement ce que le C# ecrit.</summary>
    [Fact]
    public void FixtureCSharp_EstLaSortieExacteDuCSharp()
    {
        var expected = File.ReadAllText(Path.Combine(Fixtures, "layout-csharp-1.0.3.json"));
        Assert.Equal(expected, SaveText(Load("layout-csharp-1.0.3.json")));
    }

    /// <summary>Retour a la version C# : un profil ecrit par Rust se relit a l'identique.</summary>
    [Fact]
    public void ProfilEcritParRust_ReluParLeCSharp_SansPerte()
    {
        var fromRust = Load("layout-rust.json");
        Assert.False(File.Exists(Path.Combine(_dir, "layout-rust.json.bak"))); // pas considere comme abime
        Assert.Equal(3, fromRust.Widgets.Count);
        Assert.Equal(SaveText(Load("layout-csharp-1.0.3.json")), SaveText(fromRust));
    }
}
