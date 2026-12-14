using System.Diagnostics;
using System.Globalization;
using System.Text.Json;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using Hub.Core;
using Hub.Windows;

namespace Hub.Widgets;

/// <summary>Element du lanceur : une appli (identifiant shell:AppsFolder) ou un site (adresse).</summary>
public sealed record LaunchItem(bool IsApp, string Name, string Target)
{
    public string Key => (IsApp ? "app:" : "site:") + Target;
}

/// <summary>Logique pure du lanceur (testee) : onglets, favoris, recents, recherche, appli ouverte.</summary>
public static class LauncherLogic
{
    public const int MaxRecents = 8;

    public static List<string> ParseKeys(string? json)
    {
        try { return JsonSerializer.Deserialize<List<string>>(json ?? "[]")?.Where(k => k.Length > 0).Distinct().ToList() ?? new(); }
        catch (JsonException) { return new(); }
    }

    /// <summary>Lance : l'element passe en tete des recents (sans doublon, 8 au plus).</summary>
    public static List<string> AddRecent(IEnumerable<string> recents, string key) =>
        new[] { key }.Concat(recents.Where(k => k != key)).Take(MaxRecents).ToList();

    public static List<string> Toggle(IEnumerable<string> keys, string key)
    {
        var list = keys.ToList();
        if (!list.Remove(key)) list.Add(key);
        return list;
    }

    /// <summary>Elements d'une liste de cles, dans l'ordre des cles (les cles inconnues sont ignorees).</summary>
    public static List<LaunchItem> ByKeys(IEnumerable<string> keys, IEnumerable<LaunchItem> known)
    {
        var map = known.GroupBy(i => i.Key).ToDictionary(g => g.Key, g => g.First());
        return keys.Where(map.ContainsKey).Select(k => map[k]).ToList();
    }

    /// <summary>Recherche facon Spotlight : le nom qui commence par le texte d'abord, puis celui qui le contient.</summary>
    public static List<LaunchItem> Search(IEnumerable<LaunchItem> items, string query, int max = 12)
    {
        var q = query.Trim();
        if (q.Length == 0) return new();
        return items.Where(i => i.Name.Contains(q, StringComparison.CurrentCultureIgnoreCase))
                    .GroupBy(i => (i.IsApp, i.Name.ToLowerInvariant())).Select(g => g.First()) // meme appli sous deux identifiants : une seule ligne
                    .OrderBy(i => i.Name.StartsWith(q, StringComparison.CurrentCultureIgnoreCase) ? 0 : 1)
                    .ThenBy(i => i.Name.Length).Take(max).ToList();
    }

    /// <summary>Noms de processus possibles pour une appli : « C:\…\Spotify.exe » -> spotify, « com.squirrel.Discord.Discord » -> discord.</summary>
    public static IEnumerable<string> ProcessNames(string appId)
    {
        var id = appId.Split('!')[0];
        if (id.EndsWith(".exe", StringComparison.OrdinalIgnoreCase)) yield return System.IO.Path.GetFileNameWithoutExtension(id).ToLowerInvariant();
        var last = id.Split('.', '\\', '/').LastOrDefault(s => s.Length > 0);
        if (last != null && !last.Equals("exe", StringComparison.OrdinalIgnoreCase)) yield return last.ToLowerInvariant();
    }

    /// <summary>Deplace l'element de la position from a la position to (glisser-deposer).</summary>
    public static List<T> Move<T>(IList<T> list, int from, int to)
    {
        var copy = list.ToList();
        if (from < 0 || from >= copy.Count || to < 0 || to >= copy.Count || from == to) return copy;
        var item = copy[from];
        copy.RemoveAt(from);
        copy.Insert(to, item);
        return copy;
    }
}

/// <summary>
/// Lanceur : applications et sites dans un seul widget, avec onglets (Applications, Sites, Favoris, Recents),
/// recherche facon Spotlight, et presentations Dock (grossissement au survol), grille, liste et carrousel.
/// Clavier, molette, menu clic droit et glisser-deposer pour reordonner. Rien ne tourne hub ferme.
/// </summary>
public sealed class LauncherWidget : IWidget, IWidgetChanged, IWidgetAdaptive
{
    private static readonly string[] Tabs = { "apps", "sites", "favorites", "recents" };
    private static readonly string[] TabNames = { "Applications", "Sites", "Favoris", "Récents" };
    private readonly WidgetInstance _instance;
    private readonly TextBox _search = new() { BorderThickness = new Thickness(0), Background = Brushes.Transparent, Foreground = Brushes.White, CaretBrush = Brushes.White, VerticalContentAlignment = VerticalAlignment.Center, FontSize = 13 };
    private readonly TextBlock _placeholder = new() { Text = "Rechercher une appli ou un site…", Opacity = 0.45, IsHitTestVisible = false, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(2, 0, 0, 0), FontSize = 13 };
    private readonly StackPanel _tabs = new() { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 10, 0, 10) };
    private readonly Decorator _content = new();
    private readonly Dictionary<string, ImageSource?> _icons = new();
    private readonly HashSet<string> _running = new();
    private List<LaunchItem> _shown = new();
    private List<AppEntry>? _installed;
    private WidgetShape? _shape;
    private string _tab = "apps";
    private int _selected;
    private Point? _dragStart;

    public LauncherWidget(WidgetInstance instance)
    {
        _instance = instance;
        Parts = new TextParts(instance);
        var header = Parts.DefineHeader("Lanceur", "apps", Color.FromRgb(0x3F, 0x7B, 0xF5));
        Parts.Define("names", "Noms", new TextDefaults(GlassTheme.MetaSize + 0.5, FontWeights.Normal, 0.85));

        // champ de recherche facon Spotlight
        var field = new Grid();
        field.Children.Add(_placeholder);
        field.Children.Add(_search);
        var searchRow = new DockPanel();
        var glass = Icons.Shape("search", 14, new SolidColorBrush(Color.FromArgb(0x99, 0xFF, 0xFF, 0xFF)));
        glass.Margin = new Thickness(0, 0, 8, 0);
        glass.VerticalAlignment = VerticalAlignment.Center;
        DockPanel.SetDock(glass, Dock.Left);
        searchRow.Children.Add(glass);
        searchRow.Children.Add(field);
        var searchBox = new Border
        {
            Child = searchRow, CornerRadius = new CornerRadius(10), Padding = new Thickness(10, 5, 10, 5), Height = 34,
            Background = new SolidColorBrush(Color.FromArgb(0x1F, 0xFF, 0xFF, 0xFF)), BorderBrush = new SolidColorBrush(Color.FromArgb(0x26, 0xFF, 0xFF, 0xFF)), BorderThickness = new Thickness(1),
        };
        _search.TextChanged += (_, _) => { _placeholder.Visibility = _search.Text.Length == 0 ? Visibility.Visible : Visibility.Collapsed; _selected = 0; Render(); };
        _search.PreviewKeyDown += OnKey;
        _search.PreviewMouseLeftButtonDown += (_, e) => e.Handled = false; // le champ prend le clavier, le widget ne bouge pas

        var top = new StackPanel();
        top.Children.Add(header);
        top.Children.Add(searchBox);
        top.Children.Add(_tabs);
        var root = new DockPanel { Background = Brushes.Transparent };
        DockPanel.SetDock(top, Dock.Top);
        root.Children.Add(top);
        root.Children.Add(_content);
        root.PreviewMouseWheel += OnWheel;
        View = root;
        Render();
    }

    public event Action? Changed;
    public FrameworkElement View { get; }
    public TextParts Parts { get; }

    private List<LaunchItem> Apps => AppList.Parse(_instance.Options.GetValueOrDefault("apps")).Select(a => new LaunchItem(true, a.Name, a.Id)).ToList();
    private List<LaunchItem> Sites => SiteList.Parse(_instance.Options.GetValueOrDefault("sites"))
        .Select(s => SiteList.NormalizeUrl(s.Url) is { } url ? new LaunchItem(false, s.Name, url) : null).OfType<LaunchItem>().ToList();
    private List<string> Favorites => LauncherLogic.ParseKeys(_instance.Options.GetValueOrDefault("favorites"));
    private List<string> Recents => LauncherLogic.ParseKeys(_instance.Options.GetValueOrDefault("recents"));
    private List<LaunchItem> Known => Apps.Concat(Sites).Concat(RecentlySearched).ToList();
    private List<LaunchItem> RecentlySearched => LauncherLogic.ParseKeys(_instance.Options.GetValueOrDefault("extra"))
        .Select(k => k.StartsWith("app:", StringComparison.Ordinal) ? new LaunchItem(true, ExtraName(k), k[4..]) : null).OfType<LaunchItem>().ToList();

    private string ExtraName(string key) => _instance.Options.GetValueOrDefault("name:" + key) ?? key;

    public void Resume() { RefreshRunning(); Render(); }
    public void Pause() { _search.Text = ""; }
    public void ApplyOptions() => Render();

    public void SetShape(WidgetShape shape)
    {
        var before = Mode;
        _shape = shape;
        if (Mode != before) Render();
    }

    /// <summary>« auto » : Dock pour un bandeau ou une petite carte, sinon grille.</summary>
    private string Mode => (_instance.Options.GetValueOrDefault("mode") ?? "auto") switch
    {
        "dock" => "dock", "grid" => "grid", "list" => "list", "carousel" => "carousel",
        _ => _shape is { Banner: true } || _shape is { Size: WidgetSizeClass.Compact, Horizontal: true } ? "dock" : _shape is { Size: WidgetSizeClass.Compact } ? "list" : "grid",
    };

    /// <summary>Applis ouvertes : lues a l'ouverture du hub seulement (pas de surveillance permanente).</summary>
    private void RefreshRunning()
    {
        _running.Clear();
        try { foreach (var p in Process.GetProcesses()) { _running.Add(p.ProcessName.ToLowerInvariant()); p.Dispose(); } }
        catch (Exception) { } // processus proteges : on garde ce qu'on a pu lire
    }

    private bool IsRunning(LaunchItem item) => item.IsApp && LauncherLogic.ProcessNames(item.Target).Any(_running.Contains);

    // ---------- affichage ----------

    private void Render()
    {
        Parts.Forget("names");
        BuildTabs();
        var searching = _search.Text.Trim().Length > 0;
        _tabs.Visibility = searching || Mode == "dock" ? Visibility.Collapsed : Visibility.Visible; // Dock : une rangee compacte, sans onglets
        _shown = searching ? SearchAll() : _tab switch
        {
            "sites" => Sites,
            "favorites" => LauncherLogic.ByKeys(Favorites, Known),
            "recents" => LauncherLogic.ByKeys(Recents, Known),
            _ => Apps,
        };
        _selected = Math.Clamp(_selected, 0, Math.Max(0, _shown.Count - 1));
        if (_shown.Count == 0) { _content.Child = Empty(searching); return; }
        _content.Child = searching ? Scroll(ListOf(_shown)) : Mode switch
        {
            "dock" => DockOf(_shown),
            "list" => Scroll(ListOf(_shown)),
            "carousel" => Carousel(_shown),
            _ => Scroll(GridOf(_shown)),
        };
    }

    private FrameworkElement Empty(bool searching) => searching
        ? WidgetUi.EmptyState("apps", "Aucun résultat", "Essaie un autre nom")
        : _tab switch
        {
            "sites" => WidgetUi.EmptyState("globe", "Aucun site", "Clic droit › Réglages pour en ajouter"),
            "favorites" => WidgetUi.EmptyState("apps", "Pas encore de favoris", "Clic droit sur une appli ou un site › Ajouter aux favoris"),
            "recents" => WidgetUi.EmptyState("apps", "Rien d'ouvert récemment", "Ce que tu lances ici apparaîtra dans cet onglet"),
            _ => WidgetUi.EmptyState("apps", "Aucune application", "Clic droit › Réglages pour en choisir"),
        };

    private void BuildTabs()
    {
        _tabs.Children.Clear();
        for (var i = 0; i < Tabs.Length; i++)
        {
            var id = Tabs[i];
            var selected = id == _tab;
            var pill = new Border
            {
                Child = new TextBlock { Text = TabNames[i], FontSize = GlassTheme.SecondarySize, FontWeight = selected ? FontWeights.SemiBold : FontWeights.Normal },
                CornerRadius = new CornerRadius(12), Padding = new Thickness(11, 4, 11, 5), Margin = new Thickness(0, 0, 6, 0), Cursor = Cursors.Hand,
                Background = new SolidColorBrush(selected ? Color.FromArgb(0xE6, 0xFF, 0xFF, 0xFF) : Color.FromArgb(0x1A, 0xFF, 0xFF, 0xFF)),
            };
            System.Windows.Documents.TextElement.SetForeground(pill, selected ? new SolidColorBrush(Color.FromRgb(0x14, 0x14, 0x18)) : Brushes.White);
            pill.PreviewMouseLeftButtonDown += (_, e) => { e.Handled = true; _tab = id; _selected = 0; Render(); };
            _tabs.Children.Add(pill);
        }
    }

    private static ScrollViewer Scroll(UIElement content) =>
        new() { Content = content, VerticalScrollBarVisibility = ScrollBarVisibility.Hidden, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled, Focusable = false };

    private UIElement GridOf(List<LaunchItem> items)
    {
        var panel = new WrapPanel();
        for (var i = 0; i < items.Count; i++)
        {
            var icon = Icon(items[i], 48, i == _selected);
            var name = Parts.Create("names", items[i].Name);
            name.TextAlignment = TextAlignment.Center;
            name.TextWrapping = TextWrapping.Wrap;
            name.TextTrimming = TextTrimming.CharacterEllipsis;
            name.MaxHeight = name.FontSize * 2.7;
            name.Margin = new Thickness(0, 6, 0, 0);
            var cell = new StackPanel { Width = 78, Margin = new Thickness(0, 0, 4, 10) };
            cell.Children.Add(icon);
            cell.Children.Add(name);
            panel.Children.Add(Interactive(cell, items[i], i));
        }
        return panel;
    }

    private UIElement ListOf(List<LaunchItem> items)
    {
        var panel = new StackPanel();
        for (var i = 0; i < items.Count; i++)
        {
            var icon = Icon(items[i], 30, false, dot: false); // la liste ecrit « Ouverte »
            icon.Margin = new Thickness(0, 0, 12, 0);
            var name = new TextBlock { Text = items[i].Name, FontSize = 13, VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis };
            var kind = new TextBlock { Text = items[i].IsApp ? (IsRunning(items[i]) ? "Ouverte" : "Application") : "Site", FontSize = GlassTheme.MetaSize, Opacity = 0.5, VerticalAlignment = VerticalAlignment.Center };
            var row = new DockPanel();
            DockPanel.SetDock(icon, Dock.Left);
            DockPanel.SetDock(kind, Dock.Right);
            row.Children.Add(icon); row.Children.Add(kind); row.Children.Add(name);
            var line = new Border
            {
                Child = row, CornerRadius = new CornerRadius(10), Padding = new Thickness(8, 5, 10, 5), Margin = new Thickness(0, 0, 0, 2),
                Background = new SolidColorBrush(i == _selected && _search.Text.Length > 0 ? Color.FromArgb(0x2E, 0xFF, 0xFF, 0xFF) : Color.FromArgb(0, 0, 0, 0)),
            };
            panel.Children.Add(Interactive(line, items[i], i));
        }
        return panel;
    }

    /// <summary>Dock : une rangee d'icones qui grossissent pres de la souris (effet magnetique), point sous les applis ouvertes.</summary>
    private UIElement DockOf(List<LaunchItem> items)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Bottom };
        var icons = new List<(FrameworkElement cell, ScaleTransform zoom)>();
        for (var i = 0; i < items.Count; i++)
        {
            var zoom = new ScaleTransform(1, 1);
            var icon = Icon(items[i], 40, i == _selected);
            var cell = new StackPanel { Margin = new Thickness(5, 0, 5, 0), RenderTransformOrigin = new Point(0.5, 1), RenderTransform = zoom, ToolTip = items[i].Name };
            cell.Children.Add(icon);
            row.Children.Add(Interactive(cell, items[i], i));
            icons.Add((cell, zoom));
        }
        var dock = new Border
        {
            Child = row, CornerRadius = new CornerRadius(18), Padding = new Thickness(10, 16, 10, 8), Margin = new Thickness(0, 8, 0, 0), HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center,
            Background = new SolidColorBrush(Color.FromArgb(0x14, 0xFF, 0xFF, 0xFF)), ClipToBounds = false,
        };
        dock.MouseMove += (_, e) =>
        {
            if (!GlassTheme.Animations) return;
            foreach (var (cell, zoom) in icons)
            {
                var center = cell.TranslatePoint(new Point(cell.ActualWidth / 2, 0), dock).X;
                var d = Math.Abs(e.GetPosition(dock).X - center);
                zoom.ScaleX = zoom.ScaleY = 1 + 0.45 * Math.Max(0, 1 - d / 110); // grossit avec la proximite
            }
        };
        dock.MouseLeave += (_, _) =>
        {
            foreach (var (_, zoom) in icons)
            {
                var back = new DoubleAnimation(1, TimeSpan.FromMilliseconds(220)) { EasingFunction = new QuadraticEase { EasingMode = EasingMode.EaseOut }, FillBehavior = FillBehavior.Stop };
                back.Completed += (_, _) => zoom.ScaleX = zoom.ScaleY = 1;
                zoom.BeginAnimation(ScaleTransform.ScaleXProperty, back);
                zoom.BeginAnimation(ScaleTransform.ScaleYProperty, back);
            }
        };
        return new ScrollViewer { Content = dock, HorizontalScrollBarVisibility = ScrollBarVisibility.Hidden, VerticalScrollBarVisibility = ScrollBarVisibility.Disabled, VerticalContentAlignment = VerticalAlignment.Center, Focusable = false };
    }

    /// <summary>Carrousel : l'element choisi au centre en grand, deux de chaque cote ; molette et fleches du clavier.</summary>
    private UIElement Carousel(List<LaunchItem> items)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
        // positions -2..2 autour de l'element choisi ; avec peu d'elements, chacun n'apparait qu'une fois (le plus proche gagne)
        var used = new HashSet<int>();
        var slots = new[] { 0, -1, 1, -2, 2 }.Select(d => (d, index: AppList.Wrap(_selected + d, items.Count)))
                                             .Where(s => used.Add(s.index)).OrderBy(s => s.d).ToList();
        foreach (var (d, index) in slots)
        {
            var size = d == 0 ? 72 : Math.Abs(d) == 1 ? 46 : 36;
            var icon = Icon(items[index], size, d == 0);
            icon.Opacity = d == 0 ? 1 : Math.Abs(d) == 1 ? 0.8 : 0.5;
            var cell = new StackPanel { Margin = new Thickness(8, 0, 8, 0), VerticalAlignment = VerticalAlignment.Center };
            cell.Children.Add(icon);
            row.Children.Add(Interactive(cell, items[index], index));
        }
        var name = Parts.Create("names", items[_selected].Name);
        name.HorizontalAlignment = HorizontalAlignment.Center;
        name.FontWeight = FontWeights.SemiBold;
        name.Margin = new Thickness(0, 10, 0, 0);
        var stack = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        stack.Children.Add(row);
        stack.Children.Add(name);
        return stack;
    }

    /// <summary>Icone nette (logo haute definition de l'appli, icone du site) avec point « ouverte » et halo de selection.</summary>
    private FrameworkElement Icon(LaunchItem item, double size, bool selected, bool dot = true)
    {
        var image = new Image { Width = size, Height = size };
        RenderOptions.SetBitmapScalingMode(image, BitmapScalingMode.HighQuality);
        var tile = new Border
        {
            Width = size + 14, Height = size + 14, CornerRadius = new CornerRadius((size + 14) * 0.26), HorizontalAlignment = HorizontalAlignment.Center,
            Background = new SolidColorBrush(selected ? Color.FromArgb(0x30, 0xFF, 0xFF, 0xFF) : Color.FromArgb(0x10, 0xFF, 0xFF, 0xFF)),
            BorderBrush = selected ? new SolidColorBrush(Color.FromArgb(0x40, 0xFF, 0xFF, 0xFF)) : null, BorderThickness = new Thickness(selected ? 1 : 0),
            Child = image,
        };
        if (_icons.TryGetValue(item.Key, out var cached) && cached != null) image.Source = cached;
        else if (item.IsApp)
        {
            image.Source = _icons[item.Key] = ShellApps.Icon(item.Target, 96);
            if (item.Target.Contains('!')) _ = SharpenAsync(item, image); // appli du Store : vrai logo du paquet
        }
        else
        {
            var letter = new TextBlock { Text = item.Name.Length > 0 ? item.Name[..1].ToUpper(CultureInfo.CurrentCulture) : "?", FontSize = size * 0.45, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
            tile.Child = letter;
            _ = SiteIconAsync(item, tile, image);
        }
        if (!dot || !IsRunning(item)) return tile;
        var stack = new StackPanel();
        stack.Children.Add(tile);
        stack.Children.Add(new System.Windows.Shapes.Ellipse { Width = 5, Height = 5, Fill = Brushes.White, Opacity = 0.85, Margin = new Thickness(0, 4, 0, 0), HorizontalAlignment = HorizontalAlignment.Center });
        return stack;
    }

    private async Task SharpenAsync(LaunchItem item, Image image)
    {
        if (await ShellApps.PackagedLogoAsync(item.Target, 128) is { } logo) { _icons[item.Key] = logo; image.Source = logo; }
    }

    /// <summary>Icone du site, prise sur le site lui-meme : apple-touch-icon (grande, nette) puis favicon.</summary>
    private async Task SiteIconAsync(LaunchItem item, Border tile, Image image)
    {
        if (!_icons.TryGetValue(item.Key, out var img))
        {
            var uri = new Uri(item.Target);
            var origin = $"{uri.Scheme}://{uri.Host}";
            img = await WidgetHttp.ImageAsync(origin + "/apple-touch-icon.png", 128) ?? await WidgetHttp.ImageAsync(origin + "/favicon.ico", 64);
            _icons[item.Key] = img;
        }
        if (img == null) return;
        image.Source = img;
        tile.Child = image;
    }

    // ---------- interactions ----------

    /// <summary>Clic : lance. Clic droit : menu. Glisser : reordonner (onglets Applications et Sites).</summary>
    private FrameworkElement Interactive(FrameworkElement element, LaunchItem item, int index)
    {
        if (element is Panel p) p.Background ??= Brushes.Transparent;
        element.Cursor = Cursors.Hand;
        element.ToolTip ??= item.Name;
        element.AllowDrop = true;
        element.MouseLeftButtonDown += (_, e) => { e.Handled = true; _dragStart = e.GetPosition(View); };
        element.MouseLeftButtonUp += (_, e) => { e.Handled = true; if (_dragStart != null) { _dragStart = null; Launch(item); } };
        element.MouseMove += (_, e) =>
        {
            if (_dragStart is not { } start || e.LeftButton != MouseButtonState.Pressed || !CanReorder) return;
            var p2 = e.GetPosition(View);
            if (Math.Abs(p2.X - start.X) < 8 && Math.Abs(p2.Y - start.Y) < 8) return;
            _dragStart = null;
            DragDrop.DoDragDrop(element, new DataObject("hub-launch-index", index), DragDropEffects.Move);
        };
        element.Drop += (_, e) =>
        {
            if (e.Data.GetData("hub-launch-index") is int from) Reorder(from, index);
            e.Handled = true;
        };
        element.ContextMenu = Menu(item);
        return element;
    }

    private bool CanReorder => _search.Text.Length == 0 && (_tab is "apps" or "sites" or "favorites");

    private void Reorder(int from, int to)
    {
        switch (_tab)
        {
            case "apps":
                _instance.Options["apps"] = AppList.Serialize(LauncherLogic.Move(AppList.Parse(_instance.Options.GetValueOrDefault("apps")), from, to));
                break;
            case "sites":
                _instance.Options["sites"] = SiteList.Serialize(LauncherLogic.Move(SiteList.Parse(_instance.Options.GetValueOrDefault("sites")), from, to));
                break;
            case "favorites":
                _instance.Options["favorites"] = JsonSerializer.Serialize(LauncherLogic.Move(Favorites, from, to));
                break;
        }
        Changed?.Invoke();
        Render();
    }

    private ContextMenu Menu(LaunchItem item)
    {
        var menu = new ContextMenu();
        void Add(string header, Action action, bool danger = false)
        {
            var mi = new MenuItem { Header = header };
            if (danger) mi.Style = (Style?)Application.Current?.TryFindResource("Hub.DangerMenuItem");
            mi.Click += (_, _) => action();
            menu.Items.Add(mi);
        }
        Add("Ouvrir", () => Launch(item));
        Add(Favorites.Contains(item.Key) ? "Retirer des favoris" : "Ajouter aux favoris", () => Save("favorites", LauncherLogic.Toggle(Favorites, item.Key)));
        if (_tab == "recents") Add("Retirer des récents", () => Save("recents", Recents.Where(k => k != item.Key).ToList()));
        if (item.IsApp && Apps.All(a => a.Key != item.Key))
            Add("Ajouter au lanceur", () => { var list = AppList.Parse(_instance.Options.GetValueOrDefault("apps")); list.Add(new AppEntry(item.Name, item.Target)); _instance.Options["apps"] = AppList.Serialize(list); Changed?.Invoke(); Render(); });
        else if (!_search.Text.Any())
            Add("Retirer du lanceur", () => Remove(item), danger: true);
        return menu;
    }

    private void Remove(LaunchItem item)
    {
        if (item.IsApp) _instance.Options["apps"] = AppList.Serialize(AppList.Parse(_instance.Options.GetValueOrDefault("apps")).Where(a => a.Id != item.Target));
        else _instance.Options["sites"] = SiteList.Serialize(SiteList.Parse(_instance.Options.GetValueOrDefault("sites")).Where(s => SiteList.NormalizeUrl(s.Url) != item.Target));
        Save("favorites", Favorites.Where(k => k != item.Key).ToList());
    }

    private void Save(string key, List<string> keys)
    {
        _instance.Options[key] = JsonSerializer.Serialize(keys);
        Changed?.Invoke();
        Render();
    }

    /// <summary>Lancement direct, sans animation qui retarde ; l'element passe dans les recents.</summary>
    private void Launch(LaunchItem item)
    {
        bool ok;
        try
        {
            if (item.IsApp) ok = ShellApps.Launch(item.Target);
            else { Browsers.Open(item.Target, _instance.Options.GetValueOrDefault(Browsers.Option)); ok = true; }
        }
        catch (Exception) { ok = false; }
        if (!ok) return;
        if (item.IsApp && Apps.All(a => a.Key != item.Key))
        {
            // appli trouvee par la recherche : on retient son nom pour l'onglet Recents
            _instance.Options["name:" + item.Key] = item.Name;
            _instance.Options["extra"] = JsonSerializer.Serialize(LauncherLogic.AddRecent(LauncherLogic.ParseKeys(_instance.Options.GetValueOrDefault("extra")), item.Key));
        }
        _instance.Options["recents"] = JsonSerializer.Serialize(LauncherLogic.AddRecent(Recents, item.Key));
        Changed?.Invoke();
        (Window.GetWindow(View) as HubWindow)?.CloseHub();
    }

    /// <summary>Recherche dans les applis du lanceur, ses sites et toutes les applis installees.</summary>
    private List<LaunchItem> SearchAll()
    {
        _installed ??= ShellApps.AllInstalled(); // lue une fois, a la premiere recherche
        var all = Apps.Concat(Sites).Concat(_installed.Select(a => new LaunchItem(true, a.Name, a.Id)));
        return LauncherLogic.Search(all, _search.Text);
    }

    private void OnKey(object sender, KeyEventArgs e)
    {
        if (_shown.Count == 0) return;
        switch (e.Key)
        {
            case Key.Down or Key.Right: _selected = (_selected + 1) % _shown.Count; break;
            case Key.Up or Key.Left: _selected = (_selected - 1 + _shown.Count) % _shown.Count; break;
            case Key.Enter: Launch(_shown[_selected]); e.Handled = true; return;
            case Key.Escape when _search.Text.Length > 0: _search.Text = ""; e.Handled = true; return;
            default: return;
        }
        e.Handled = true;
        Render();
    }

    private void OnWheel(object sender, MouseWheelEventArgs e)
    {
        if (Mode != "carousel" || _search.Text.Length > 0 || _shown.Count < 2) return; // le Dock defile seul (ScrollViewer horizontal)
        e.Handled = true;
        _selected = AppList.Wrap(_selected + (e.Delta > 0 ? -1 : 1), _shown.Count);
        Render();
    }

    public FrameworkElement? CreateSettingsView()
    {
        var panel = new StackPanel { Width = 380 };
        panel.Children.Add(new TextBlock { Text = "Présentation", Foreground = Brushes.Gainsboro });
        var mode = new ComboBox { Width = 240, HorizontalAlignment = HorizontalAlignment.Left, Margin = new Thickness(0, 2, 0, 12) };
        foreach (var (id, name) in new[] { ("auto", "Automatique (selon la taille)"), ("dock", "Dock"), ("grid", "Grille"), ("list", "Liste"), ("carousel", "Carrousel") })
        {
            var item = new ComboBoxItem { Content = name, Tag = id };
            mode.Items.Add(item);
            if (id == (_instance.Options.GetValueOrDefault("mode") ?? "auto")) mode.SelectedItem = item;
        }
        if (mode.SelectedItem == null) mode.SelectedIndex = 0;
        mode.SelectionChanged += (_, _) => _instance.Options["mode"] = (string)((ComboBoxItem)mode.SelectedItem).Tag;
        panel.Children.Add(mode);
        // memes reglages que les widgets Applications et Sites (ils ecrivent dans les options de ce widget)
        panel.Children.Add(new TextBlock { Text = "Applications", Foreground = Brushes.Gainsboro, FontWeight = FontWeights.SemiBold, Margin = new Thickness(0, 0, 0, 4) });
        if (new AppsWidget(_instance).CreateSettingsView() is { } apps) panel.Children.Add(apps);
        panel.Children.Add(new TextBlock { Text = "Sites", Foreground = Brushes.Gainsboro, FontWeight = FontWeights.SemiBold, Margin = new Thickness(0, 14, 0, 4) });
        if (new SitesWidget(_instance).CreateSettingsView() is { } sites)
        {
            if (sites is Panel sp && sp.Children.Count > 0 && sp.Children[^1] is FrameworkElement browser) sp.Children.Remove(browser); // le choix du navigateur est ajoute une fois, plus bas
            panel.Children.Add(sites);
        }
        panel.Children.Add(Browsers.Picker(_instance));
        return panel;
    }
}
