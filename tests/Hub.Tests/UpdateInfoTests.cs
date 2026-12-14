using Hub.Core;

namespace Hub.Tests;

public class UpdateInfoTests
{
    private static string Release(string tag, string exeUrl, string shaUrl) => $$"""
        {"tag_name":"{{tag}}","body":"Nouveau widget","assets":[
          {"name":"Hub.exe","browser_download_url":"{{exeUrl}}"},
          {"name":"Hub.exe.sha256","browser_download_url":"{{shaUrl}}"}]}
        """;

    private const string Base = "https://github.com/H3hsyx/hub-app/releases/download/v1.2.0/";

    [Fact]
    public void Release_Valide()
    {
        var info = UpdateInfo.Parse(Release("v1.2.0", Base + "Hub.exe", Base + "Hub.exe.sha256"))!;
        Assert.Equal(new Version(1, 2, 0), info.Version);
        Assert.Equal("Nouveau widget", info.Notes);
        Assert.EndsWith("/Hub.exe", info.ExeUrl);
    }

    [Fact]
    public void FichierHorsDuDepot_Refuse() =>
        Assert.Null(UpdateInfo.Parse(Release("v9.0.0", "https://exemple.com/Hub.exe", Base + "Hub.exe.sha256")));

    [Theory]
    [InlineData("{}")]
    [InlineData("pas du json")]
    [InlineData("""{"tag_name":"version-beta","assets":[]}""")]
    public void ReponseInvalide_Null(string json) => Assert.Null(UpdateInfo.Parse(json));

    [Theory]
    [InlineData("1.0.0", "1.0.1", true)]
    [InlineData("1.0.0", "1.0", false)]   // 1.0 = 1.0.0
    [InlineData("1.2.0", "1.1.9", false)]
    [InlineData("1.0.0.0", "1.0.0", false)]
    public void PlusRecente(string installed, string latest, bool expected) =>
        Assert.Equal(expected, UpdateInfo.IsNewer(Version.Parse(installed), Version.Parse(latest)));

    [Fact]
    public void Empreinte()
    {
        var hash = new string('a', 63) + "B";
        Assert.Equal(hash.ToLowerInvariant(), UpdateInfo.ParseSha256(hash + "  Hub.exe\n"));
        Assert.Null(UpdateInfo.ParseSha256("trop court"));
        Assert.Null(UpdateInfo.ParseSha256(new string('z', 64)));
    }
}
