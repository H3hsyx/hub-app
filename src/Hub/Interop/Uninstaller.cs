using System.Diagnostics;
using System.IO;
using Microsoft.Win32;

namespace Hub.Interop;

/// <summary>
/// Desinstallation propre, lancee depuis les reglages : retire tout ce que le hub a ecrit sur le PC
/// (demarrage avec Windows, raccourcis, identifiant des notifications), et au choix ses reglages.
/// Les fichiers sont effaces par une commande cachee qui attend la fermeture du hub (un .exe ouvert ne peut pas s'effacer).
/// </summary>
public static class Uninstaller
{
    /// <summary>true : la version en un seul .exe (amis) efface aussi son fichier ; false : version de developpement.</summary>
    public static readonly bool DeletesExe = true;

    public static string SettingsFolder => Path.GetDirectoryName(Hub.Core.LayoutStore.DefaultPath)!;

    /// <summary>Commande qui, 2 s apres la fermeture, efface les fichiers demandes (chemins entre guillemets).</summary>
    public static string? CleanupCommand(string? exePath, string? settingsFolder)
    {
        var targets = new List<string>();
        if (exePath != null) targets.Add($"del /f /q \"{exePath}\"");
        if (settingsFolder != null) targets.Add($"rmdir /s /q \"{settingsFolder}\"");
        return targets.Count == 0 ? null : "/c ping -n 3 127.0.0.1 >nul & " + string.Join(" & ", targets);
    }

    public static void Run(bool deleteSettings)
    {
        Try(() => { using var run = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Run", writable: true); run?.DeleteValue("Hub", false); });
        Try(() => Registry.CurrentUser.DeleteSubKeyTree(@"Software\Classes\AppUserModelId\" + Toasts.AppId, false));
        foreach (var folder in new[] { Environment.SpecialFolder.Startup, Environment.SpecialFolder.Programs })
            Try(() => File.Delete(Path.Combine(Environment.GetFolderPath(folder), "Hub.lnk")));

        var exe = DeletesExe ? Environment.ProcessPath : null;
        if (CleanupCommand(exe, deleteSettings ? SettingsFolder : null) is { } command)
            Try(() => Process.Start(new ProcessStartInfo("cmd.exe", command) { CreateNoWindow = true, UseShellExecute = false, WindowStyle = ProcessWindowStyle.Hidden })?.Dispose());
    }

    private static void Try(Action action)
    {
        try { action(); } catch (Exception) { } // une etape impossible n'empeche pas les autres
    }
}
