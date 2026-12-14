using System.Text.Json;

namespace Hub.Core;

/// <summary>Derniere version publiee (release GitHub) : numero, notes, adresses du .exe et de son empreinte SHA-256.</summary>
public sealed record UpdateInfo(Version Version, string Notes, string ExeUrl, string ShaUrl)
{
    public const string Repository = "H3hsyx/hub-app";
    public const string LatestApi = "https://api.github.com/repos/" + Repository + "/releases/latest";
    // les fichiers ne sont acceptes que depuis les releases de ce depot (une reponse alteree ne peut pas faire telecharger autre chose)
    private const string AllowedPrefix = "https://github.com/" + Repository + "/releases/download/";

    /// <summary>Reponse de l'API GitHub -> mise a jour ; null si incomplete ou si un fichier vient d'ailleurs.</summary>
    public static UpdateInfo? Parse(string json)
    {
        try
        {
            using var doc = JsonDocument.Parse(json);
            var r = doc.RootElement;
            var tag = r.GetProperty("tag_name").GetString()?.TrimStart('v', 'V');
            if (tag == null || !Version.TryParse(tag, out var version)) return null;
            string? Asset(string name) => r.GetProperty("assets").EnumerateArray()
                .Where(a => string.Equals(a.GetProperty("name").GetString(), name, StringComparison.OrdinalIgnoreCase))
                .Select(a => a.GetProperty("browser_download_url").GetString()).FirstOrDefault();
            var exe = Asset("Hub.exe");
            var sha = Asset("Hub.exe.sha256");
            if (exe == null || sha == null || !exe.StartsWith(AllowedPrefix, StringComparison.Ordinal) || !sha.StartsWith(AllowedPrefix, StringComparison.Ordinal)) return null;
            var notes = r.TryGetProperty("body", out var b) ? b.GetString() ?? "" : "";
            return new UpdateInfo(version, notes.Trim(), exe, sha);
        }
        catch (Exception e) when (e is JsonException or KeyNotFoundException or InvalidOperationException) { return null; }
    }

    /// <summary>Plus recente que la version installee ? (1.2 = 1.2.0)</summary>
    public static bool IsNewer(Version installed, Version latest) => Normalize(latest) > Normalize(installed);

    private static Version Normalize(Version v) => new(v.Major, v.Minor, Math.Max(0, v.Build));

    /// <summary>Contenu d'un fichier .sha256 (« abc123…  Hub.exe ») -> empreinte en minuscules ; null si invalide.</summary>
    public static string? ParseSha256(string text)
    {
        var token = text.Trim().Split((char[])[' ', '\t', '\r', '\n'], StringSplitOptions.RemoveEmptyEntries).FirstOrDefault()?.ToLowerInvariant();
        return token is { Length: 64 } && token.All(Uri.IsHexDigit) ? token : null;
    }
}
