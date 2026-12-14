using Microsoft.Win32;

namespace Hub.Interop;

/// <summary>
/// Demarrage avec Windows pour la version en un seul .exe (pas d'installeur) :
/// une entree « Hub » dans HKCU\…\Run, propre a l'utilisateur, sans droits administrateur.
/// </summary>
public static class AutoStart
{
    private const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
    private const string Name = "Hub";

    /// <summary>Commande enregistree : le chemin entre guillemets (un dossier avec des espaces reste valide).</summary>
    public static string Command(string exePath) => "\"" + exePath + "\"";

    private static string? ExePath => Environment.ProcessPath;

    public static bool IsEnabled()
    {
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(RunKey);
            return key?.GetValue(Name) is string value && ExePath != null && value == Command(ExePath);
        }
        catch (Exception) { return false; }
    }

    public static void Set(bool enabled)
    {
        try
        {
            using var key = Registry.CurrentUser.CreateSubKey(RunKey);
            if (enabled && ExePath != null) key.SetValue(Name, Command(ExePath));
            else key.DeleteValue(Name, throwOnMissingValue: false);
        }
        catch (Exception) { } // registre verrouille par une strategie : le hub marche quand meme, sans demarrage auto
    }
}
