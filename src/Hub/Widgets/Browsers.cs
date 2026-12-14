using System.Diagnostics;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using Microsoft.Win32;
using Hub.Core;

namespace Hub.Widgets;

public sealed record BrowserInfo(string Key, string Name, string Exe);

/// <summary>Navigateurs installes (ceux que Windows propose dans « Applications par defaut ») et ouverture d'un lien dans l'un d'eux.</summary>
public static class Browsers
{
    public const string Option = "browser";

    public static List<BrowserInfo> Installed()
    {
        var found = new Dictionary<string, BrowserInfo>(StringComparer.OrdinalIgnoreCase);
        foreach (var hive in new[] { Registry.CurrentUser, Registry.LocalMachine })
        {
            using var root = hive.OpenSubKey(@"SOFTWARE\Clients\StartMenuInternet");
            if (root == null) continue;
            foreach (var key in root.GetSubKeyNames())
            {
                if (key.Equals("IEXPLORE.EXE", StringComparison.OrdinalIgnoreCase) || found.ContainsKey(key)) continue; // IE renvoie vers Edge
                using var sub = root.OpenSubKey(key);
                using var cmd = sub?.OpenSubKey(@"shell\open\command");
                var exe = ExeOf(cmd?.GetValue(null) as string);
                if (exe == null || !File.Exists(exe)) continue;
                found[key] = new BrowserInfo(key, sub!.GetValue(null) as string is { Length: > 0 } n ? n : key, exe);
            }
        }
        return found.Values.OrderBy(b => b.Name, StringComparer.CurrentCultureIgnoreCase).ToList();
    }

    /// <summary>« "C:\…\firefox.exe" -osint » -> C:\…\firefox.exe</summary>
    public static string? ExeOf(string? command)
    {
        var c = (command ?? "").Trim();
        if (c.Length == 0) return null;
        if (c[0] == '"') { var end = c.IndexOf('"', 1); return end > 1 ? c[1..end] : null; }
        var exe = c.IndexOf(".exe", StringComparison.OrdinalIgnoreCase);
        return exe > 0 ? c[..(exe + 4)] : c;
    }

    /// <summary>Ouvre l'adresse dans le navigateur choisi ; navigateur par defaut s'il n'est pas (ou plus) installe.</summary>
    public static void Open(string url, string? browserKey)
    {
        var browser = string.IsNullOrEmpty(browserKey) ? null : Installed().FirstOrDefault(b => b.Key.Equals(browserKey, StringComparison.OrdinalIgnoreCase));
        if (browser != null)
        {
            try
            {
                var psi = new ProcessStartInfo(browser.Exe) { UseShellExecute = false };
                psi.ArgumentList.Add(url); // une seule valeur : pas d'injection d'options via l'adresse
                Process.Start(psi)?.Dispose();
                return;
            }
            catch (Exception e) when (e is System.ComponentModel.Win32Exception or InvalidOperationException) { }
        }
        Process.Start(new ProcessStartInfo(url) { UseShellExecute = true })?.Dispose();
    }

    /// <summary>Liste « Ouvrir les liens avec » pour les reglages d'un widget.</summary>
    public static FrameworkElement Picker(WidgetInstance instance)
    {
        var panel = new StackPanel { Margin = new Thickness(0, 10, 0, 0) };
        panel.Children.Add(new TextBlock { Text = "Ouvrir les liens avec", Foreground = Brushes.Gainsboro, Margin = new Thickness(0, 0, 0, 2) });
        var box = new ComboBox { Width = 220, HorizontalAlignment = HorizontalAlignment.Left };
        box.Items.Add(new ComboBoxItem { Content = "Navigateur par défaut", Tag = "" });
        var current = instance.Options.GetValueOrDefault(Option) ?? "";
        box.SelectedIndex = 0;
        foreach (var b in Installed())
        {
            var item = new ComboBoxItem { Content = b.Name, Tag = b.Key };
            box.Items.Add(item);
            if (b.Key.Equals(current, StringComparison.OrdinalIgnoreCase)) box.SelectedItem = item;
        }
        box.SelectionChanged += (_, _) => instance.Options[Option] = (box.SelectedItem as ComboBoxItem)?.Tag as string ?? "";
        panel.Children.Add(box);
        return panel;
    }
}
