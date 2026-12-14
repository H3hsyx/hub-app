using System.Diagnostics;
using System.IO;
using System.Net.Http;
using System.Security.Cryptography;
using Hub.Core;

namespace Hub.Interop;

/// <summary>
/// Mise a jour du .exe unique : verifie la derniere release, telecharge le nouveau .exe, controle son empreinte SHA-256,
/// le met a la place de l'ancien (un .exe en cours d'execution peut etre renomme) puis relance le hub.
/// </summary>
public static class Updater
{
    public const string UpdatedArgument = "--updated";
    private static readonly HttpClient Http = CreateClient();

    private static HttpClient CreateClient()
    {
        var c = new HttpClient { Timeout = TimeSpan.FromMinutes(10) }; // le .exe fait ~80 Mo
        c.DefaultRequestHeaders.UserAgent.ParseAdd("Hub-updater"); // l'API GitHub refuse les requetes sans User-Agent
        return c;
    }

    public static Version Current => typeof(Updater).Assembly.GetName().Version ?? new Version(1, 0, 0);

    private static string? ExePath => Environment.ProcessPath;
    private static string OldPath(string exe) => exe + ".old";

    /// <summary>Derniere version si elle est plus recente ; null sinon (ou hors ligne).</summary>
    public static async Task<UpdateInfo?> CheckAsync(Version? installed = null)
    {
        try
        {
            var info = UpdateInfo.Parse(await Http.GetStringAsync(UpdateInfo.LatestApi));
            return info != null && UpdateInfo.IsNewer(installed ?? Current, info.Version) ? info : null;
        }
        catch (Exception) { return null; } // pas de reseau, GitHub indisponible : on reessaiera plus tard
    }

    /// <summary>Telecharge, verifie et installe ; true si le nouveau hub est lance (l'appelant doit alors quitter).</summary>
    /// <param name="exePath">Fichier a remplacer (le hub en cours par defaut) ; <paramref name="launch"/> false : pas de relance (tests).</param>
    public static async Task<(bool ok, string? error)> InstallAsync(UpdateInfo info, string? exePath = null, bool launch = true)
    {
        var exe = exePath ?? ExePath;
        if (exe == null || !exe.EndsWith(".exe", StringComparison.OrdinalIgnoreCase)) return (false, "Emplacement du hub introuvable.");
        byte[] bytes;
        string? expected;
        try
        {
            bytes = await Http.GetByteArrayAsync(info.ExeUrl);
            expected = UpdateInfo.ParseSha256(await Http.GetStringAsync(info.ShaUrl));
        }
        catch (Exception) { return (false, "Téléchargement impossible. Réessaie plus tard."); }
        // le fichier recu doit etre exactement celui publie : sinon on ne remplace rien
        if (expected == null || Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant() != expected)
            return (false, "Le fichier téléchargé est abîmé ou ne correspond pas. Rien n'a été changé.");

        var old = OldPath(exe);
        try
        {
            if (File.Exists(old)) File.Delete(old);
            File.Move(exe, old);           // le .exe en cours est renomme, il continue de tourner
            try { File.WriteAllBytes(exe, bytes); }
            catch (Exception) { File.Move(old, exe); throw; } // echec : on remet l'ancien, le hub reste intact
            if (launch) Process.Start(new ProcessStartInfo(exe, UpdatedArgument) { UseShellExecute = false })?.Dispose();
            return (true, null);
        }
        catch (Exception) { return (false, "Impossible de remplacer le fichier du hub (dossier protégé ?). Rien n'a été changé."); }
    }

    /// <summary>Apres une mise a jour : supprime l'ancien .exe (quelques essais, le temps qu'il se ferme).</summary>
    public static async void CleanupOldVersion()
    {
        if (ExePath is not { } exe) return;
        var old = OldPath(exe);
        for (var i = 0; i < 20 && File.Exists(old); i++)
        {
            try { File.Delete(old); return; }
            catch (Exception) { await Task.Delay(1000); }
        }
    }
}
