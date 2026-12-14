using System.Diagnostics;
using System.Globalization;
using System.Text.Json;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using Hub.Core;

namespace Hub.Widgets;

public sealed record SiteEntry(string Name, string Url);

public static class SiteList
{
    public static List<SiteEntry> Parse(string? json)
    {
        if (string.IsNullOrWhiteSpace(json)) return new();
        try
        {
            return (JsonSerializer.Deserialize<List<SiteEntry>>(json) ?? new())
                .Where(s => s is { Name: not null, Url: not null } && NormalizeUrl(s.Url) != null).ToList();
        }
        catch (JsonException) { return new(); }
    }

    public static string Serialize(IEnumerable<SiteEntry> sites) => JsonSerializer.Serialize(sites);

    /// <summary>Adresse web utilisable (https ajoute si absent) ; null si ce n'est pas une adresse http(s).</summary>
    public static string? NormalizeUrl(string? input)
    {
        var s = (input ?? "").Trim();
        if (s.Length == 0 || s.Contains(' ')) return null;
        if (!s.Contains("://")) s = "https://" + s;
        // seulement http(s) : pas de « javascript: » ni de « file: » qui ouvriraient autre chose qu'un site
        return Uri.TryCreate(s, UriKind.Absolute, out var u) && (u.Scheme == Uri.UriSchemeHttps || u.Scheme == Uri.UriSchemeHttp) && u.Host.Contains('.')
            ? u.AbsoluteUri : null;
    }

    /// <summary>« https://www.youtube.com/… » -> « Youtube ».</summary>
    public static string DefaultName(string url)
    {
        if (!Uri.TryCreate(url, UriKind.Absolute, out var u)) return url;
        var parts = u.Host.Split('.');
        var main = parts.Length >= 2 ? parts[^2] : parts[0];
        return main.Length == 0 ? u.Host : char.ToUpper(main[0], CultureInfo.CurrentCulture) + main[1..];
    }
}

/// <summary>Grille de sites favoris ; l'icone est prise sur le site lui-meme (pas de service tiers).</summary>
public sealed class SitesWidget : IWidget
{
    private readonly WidgetInstance _instance;
    private readonly WrapPanel _grid = new();
    private readonly Dictionary<string, ImageSource?> _icons = new(); // une fois chargees, gardees : rien a faire hub ferme

    public SitesWidget(WidgetInstance instance)
    {
        _instance = instance;
        Parts = new TextParts(instance);
        var title = Parts.DefineHeader("Sites", "globe", Color.FromRgb(0x14, 0x9C, 0xB8));
        Parts.Define("names", "Noms des sites", new TextDefaults(11, FontWeights.Normal, 0.8));
        var root = new DockPanel();
        DockPanel.SetDock(title, Dock.Top);
        root.Children.Add(title);
        root.Children.Add(new ScrollViewer { Content = _grid, VerticalScrollBarVisibility = ScrollBarVisibility.Auto });
        View = root;
        Build();
    }

    public FrameworkElement View { get; }
    public TextParts Parts { get; }
    public void Resume() { }
    public void Pause() { }
    public void ApplyOptions() => Build();

    private List<SiteEntry> Sites => SiteList.Parse(_instance.Options.GetValueOrDefault("sites"));

    private void Build()
    {
        _grid.Children.Clear();
        Parts.Forget("names");
        var sites = Sites;
        if (sites.Count == 0)
        {
            _grid.Children.Add(WidgetUi.EmptyState("globe", "Aucun site", "Clic droit › Réglages pour en ajouter"));
            return;
        }
        foreach (var site in sites) _grid.Children.Add(SiteButton(site));
    }

    private UIElement SiteButton(SiteEntry site)
    {
        var url = SiteList.NormalizeUrl(site.Url)!;
        var iconHost = new Border { Width = 40, Height = 40, CornerRadius = new CornerRadius(10), Background = new SolidColorBrush(Color.FromArgb(0x1A, 0xFF, 0xFF, 0xFF)) };
        var letter = WidgetUi.Text(site.Name.Length > 0 ? site.Name[..1].ToUpper(CultureInfo.CurrentCulture) : "?", 18);
        letter.HorizontalAlignment = HorizontalAlignment.Center;
        letter.VerticalAlignment = VerticalAlignment.Center;
        iconHost.Child = letter;
        _ = LoadIconAsync(url, iconHost);

        var stack = new StackPanel { Width = 64, Margin = new Thickness(2, 2, 2, 6), Cursor = Cursors.Hand, Background = Brushes.Transparent, ToolTip = url };
        iconHost.HorizontalAlignment = HorizontalAlignment.Center;
        stack.Children.Add(iconHost);
        var name = Parts.Create("names", site.Name);
        name.HorizontalAlignment = HorizontalAlignment.Center;
        name.Margin = new Thickness(0, 4, 0, 0);
        stack.Children.Add(name);
        stack.MouseLeftButtonUp += (_, e) =>
        {
            e.Handled = true;
            try
            {
                Browsers.Open(url, _instance.Options.GetValueOrDefault(Browsers.Option));
                (Window.GetWindow(View) as Hub.Windows.HubWindow)?.CloseHub();
            }
            catch (Exception) { stack.ToolTip = "Impossible d'ouvrir ce site"; }
        };
        // un clic sur un site ne doit pas commencer a deplacer le widget
        stack.MouseLeftButtonDown += (_, e) => e.Handled = true;
        return stack;
    }

    private async Task LoadIconAsync(string url, Border host)
    {
        var uri = new Uri(url);
        var key = uri.Host;
        if (!_icons.TryGetValue(key, out var img))
        {
            img = await WidgetHttp.ImageAsync($"{uri.Scheme}://{uri.Host}/favicon.ico", 64);
            _icons[key] = img;
        }
        if (img != null) host.Child = new Image { Source = img, Width = 26, Height = 26 };
    }

    public FrameworkElement? CreateSettingsView()
    {
        var sites = Sites;
        var panel = new StackPanel();
        var rows = new StackPanel();
        void Save() => _instance.Options["sites"] = SiteList.Serialize(sites.Where(s => SiteList.NormalizeUrl(s.Url) != null));
        void Refresh()
        {
            rows.Children.Clear();
            for (var i = 0; i < sites.Count; i++)
            {
                var index = i;
                var row = new DockPanel { Margin = new Thickness(0, 0, 0, 6) };
                var remove = new Button { Content = Icons.Shape("close", 10, Brushes.Gray), Padding = new Thickness(6), ToolTip = "Retirer" };
                remove.Click += (_, _) => { sites.RemoveAt(index); Save(); Refresh(); };
                DockPanel.SetDock(remove, Dock.Right);
                var name = new TextBox { Text = sites[i].Name, Width = 90, Margin = new Thickness(0, 0, 6, 0) };
                var url = new TextBox { Text = sites[i].Url };
                name.TextChanged += (_, _) => { sites[index] = sites[index] with { Name = name.Text.Trim() }; Save(); };
                url.TextChanged += (_, _) => { sites[index] = sites[index] with { Url = url.Text.Trim() }; Save(); };
                DockPanel.SetDock(name, Dock.Left);
                row.Children.Add(remove);
                row.Children.Add(name);
                row.Children.Add(url);
                rows.Children.Add(row);
            }
        }
        panel.Children.Add(new TextBlock { Text = "Nom et adresse de chaque site", Foreground = Brushes.Gainsboro, Margin = new Thickness(0, 0, 0, 6) });
        panel.Children.Add(rows);
        var add = new Button { Content = "+ Ajouter un site", HorizontalAlignment = HorizontalAlignment.Left, Padding = new Thickness(0, 4, 0, 4) };
        add.Click += (_, _) => { sites.Add(new SiteEntry("Site", "https://")); Refresh(); };
        panel.Children.Add(add);
        Refresh();
        panel.Children.Add(Browsers.Picker(_instance));
        return panel;
    }
}
