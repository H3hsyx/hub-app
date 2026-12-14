using System.Diagnostics;
using System.Globalization;
using System.Net.Http;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Documents;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Threading;
using System.Xml.Linq;
using Hub.Core;
using Hub.Windows;

namespace Hub.Widgets;

public sealed record YouTubeVideo(string Id, string Title, string Channel, DateTimeOffset Published)
{
    public string ChannelId { get; init; } = "";
    public long Views { get; init; }
    public bool IsShort { get; init; }
    public string Url => "https://www.youtube.com/watch?v=" + Id;
    public string Thumbnail => $"https://i.ytimg.com/vi/{Id}/mqdefault.jpg"; // 320×180
}

/// <summary>
/// Dernieres videos de chaines YouTube via leurs flux publics (sans compte ni cle).
/// Seules les adresses des chaines choisies sont demandees a YouTube.
/// shortcut: le flux gratuit ne donne pas la duree des videos, pas de badge de duree sans cle d'API YouTube.
/// </summary>
public static class YouTubeApi
{
    private static readonly XNamespace Atom = "http://www.w3.org/2005/Atom";
    private static readonly XNamespace Yt = "http://www.youtube.com/xml/schemas/2015";
    private static readonly XNamespace Media = "http://search.yahoo.com/mrss/";
    private static readonly CultureInfo Fr = CultureInfo.GetCultureInfo("fr-FR");
    private static readonly Regex ChannelId = new(@"^UC[A-Za-z0-9_-]{22}$");
    private static readonly Regex Canonical = new(@"rel=""canonical"" href=""https://www\.youtube\.com/channel/(UC[A-Za-z0-9_-]{22})""");
    private static readonly Regex ExternalId = new(@"""externalId"":""(UC[A-Za-z0-9_-]{22})""");
    // seulement les images servies par YouTube : la page ne doit pas faire charger une image d'un autre site
    private static readonly Regex Avatar = new(@"<meta property=""og:image"" content=""(https://yt3\.(?:googleusercontent|ggpht)\.com/[^""]+)""");

    public static List<YouTubeVideo> ParseFeed(string xml)
    {
        try
        {
            var doc = XDocument.Parse(xml);
            return doc.Root?.Elements(Atom + "entry").Select(e => new YouTubeVideo(
                       (string?)e.Element(Yt + "videoId") ?? "",
                       (string?)e.Element(Atom + "title") ?? "",
                       (string?)e.Element(Atom + "author")?.Element(Atom + "name") ?? "",
                       DateTimeOffset.TryParse((string?)e.Element(Atom + "published"), CultureInfo.InvariantCulture, DateTimeStyles.None, out var d) ? d : DateTimeOffset.MinValue)
                   {
                       ChannelId = (string?)e.Element(Yt + "channelId") ?? "",
                       Views = long.TryParse((string?)e.Descendants(Media + "statistics").FirstOrDefault()?.Attribute("views"), out var views) ? views : 0,
                       IsShort = e.Elements(Atom + "link").Any(l => ((string?)l.Attribute("href"))?.Contains("/shorts/") == true),
                   })
                   .Where(v => v.Id.Length > 0).ToList() ?? new();
        }
        catch (System.Xml.XmlException) { return new(); }
    }

    /// <summary>Identifiant de la chaine dans sa page : lien canonique, sinon « externalId ».</summary>
    public static string? ChannelIdFromPage(string html) =>
        Canonical.Match(html) is { Success: true } m ? m.Groups[1].Value
        : ExternalId.Match(html) is { Success: true } e ? e.Groups[1].Value : null;

    public static string? AvatarFromPage(string html) => Avatar.Match(html) is { Success: true } m ? m.Groups[1].Value : null;

    /// <summary>Saisie de l'utilisateur -> (identifiant direct, ou page de la chaine a lire) ; (null, null) si refusee.</summary>
    public static (string? id, string? page) Classify(string input)
    {
        var s = input.Trim();
        if (s.Length == 0 || s.Contains(' ')) return (null, null);
        if (ChannelId.IsMatch(s)) return (s, null);
        if (s.StartsWith('@')) return (null, "https://www.youtube.com/" + s);
        if (Uri.TryCreate(s, UriKind.Absolute, out var u))
        {
            // seulement youtube.com : l'adresse saisie ne doit pas faire contacter un autre site
            if (!u.Host.EndsWith("youtube.com", StringComparison.OrdinalIgnoreCase)) return (null, null);
            var seg = u.AbsolutePath.Split('/', StringSplitOptions.RemoveEmptyEntries);
            if (seg.Length >= 2 && seg[0] == "channel" && ChannelId.IsMatch(seg[1])) return (seg[1], null);
            if (seg.Length >= 1 && seg[0].StartsWith('@')) return (null, "https://www.youtube.com/" + seg[0]);
            return (null, null);
        }
        return Regex.IsMatch(s, @"^[A-Za-z0-9._-]+$") ? (null, "https://www.youtube.com/@" + s) : (null, null);
    }

    /// <summary>Videos de toutes les chaines, sans les Shorts ni les doublons, les plus recentes d'abord.</summary>
    public static List<YouTubeVideo> Merge(IEnumerable<IEnumerable<YouTubeVideo>> feeds, int count) =>
        feeds.SelectMany(f => f).Where(v => !v.IsShort).GroupBy(v => v.Id).Select(g => g.First())
             .OrderByDescending(v => v.Published).Take(count).ToList();

    public static string FormatViews(long n) => n switch
    {
        >= 1_000_000 => Short(n / 1_000_000.0) + " M vues",
        >= 1_000 => Short(n / 1_000.0) + " k vues",
        1 => "1 vue",
        _ => n.ToString(CultureInfo.InvariantCulture) + " vues",
    };

    // « 5,2 k » mais « 91 k » : une decimale seulement sous 10
    private static string Short(double v) => v < 10 ? v.ToString("0.#", Fr) : Math.Round(v).ToString("0", Fr);

    /// <summary>Nombre de colonnes de la grille selon la largeur du widget (cartes d'environ 210 px).</summary>
    public static int Columns(double width) => Math.Clamp((int)(width / 210), 1, 4);

    /// <summary>Page d'une chaine (cookie de consentement europeen) : (identifiant, photo).</summary>
    public static async Task<(string? id, string? avatar)> ReadChannelPageAsync(string page)
    {
        using var req = new HttpRequestMessage(HttpMethod.Get, page);
        req.Headers.Add("Cookie", "SOCS=CAI"); // evite la page de consentement aux cookies (Europe)
        using var res = await WidgetHttp.Client.SendAsync(req);
        if (!res.IsSuccessStatusCode) return (null, null);
        var html = await res.Content.ReadAsStringAsync();
        return (ChannelIdFromPage(html), AvatarFromPage(html));
    }

    public static async Task<List<YouTubeVideo>> FeedAsync(string channelId) =>
        ParseFeed(await WidgetHttp.Client.GetStringAsync("https://www.youtube.com/feeds/videos.xml?channel_id=" + channelId));
}

/// <summary>Presentations du widget YouTube ; « auto » choisit selon la taille de la carte.</summary>
public static class YouTubeModes
{
    public static readonly (string Id, string Name)[] All =
    {
        ("auto", "Automatique (selon la taille)"), ("grid", "Grille"), ("list", "Liste compacte"), ("featured", "Vidéo à la une"),
        ("bento", "Bento"), ("carousel", "Carrousel horizontal"),
    };

    public static string Resolve(string? chosen, WidgetShape? shape)
    {
        if (chosen != null && chosen != "auto" && All.Any(m => m.Id == chosen)) return chosen;
        if (shape is not { } s) return "grid";
        if (s.Banner) return "carousel";
        if (s.Size == WidgetSizeClass.Compact) return "list";
        if (s.Size == WidgetSizeClass.Large) return s.Horizontal ? "bento" : "featured";
        return "grid";
    }

    /// <summary>Publiee depuis la derniere visite (et il y a moins d'une semaine) : badge « Nouveau ».</summary>
    public static bool IsNew(DateTimeOffset published, DateTimeOffset? lastSeen, DateTimeOffset now) =>
        lastSeen is { } seen && published > seen && now - published < TimeSpan.FromDays(7);

    /// <summary>Filtre par chaine puis tri chronologique, limite au nombre choisi.</summary>
    public static List<YouTubeVideo> Select(IEnumerable<YouTubeVideo> videos, string? channelId, bool oldestFirst, int count)
    {
        var filtered = videos.Where(v => channelId == null || v.ChannelId == channelId);
        return (oldestFirst ? filtered.OrderBy(v => v.Published) : filtered.OrderByDescending(v => v.Published)).Take(count).ToList();
    }
}

/// <summary>
/// Dernieres videos des chaines suivies (sans Shorts). Plusieurs presentations, filtre par chaine,
/// badge « Nouveau » pour ce qui est sorti depuis la derniere visite. Les miniatures gardent leurs couleurs,
/// le verre garde les siennes.
/// </summary>
public sealed class YouTubeWidget : IWidget, IWidgetChanged, IWidgetAdaptive
{
    private static readonly TimeSpan MaxAge = TimeSpan.FromMinutes(30);
    private static readonly Color Red = Color.FromRgb(0xFF, 0x00, 0x33);
    private readonly WidgetInstance _instance;
    private readonly Decorator _content = new();
    private readonly WrapPanel _chips = new() { Margin = new Thickness(0, 0, 0, 10) };
    private readonly Border _newBadge = new()
    {
        CornerRadius = new CornerRadius(9), Padding = new Thickness(8, 1, 8, 2), Margin = new Thickness(10, 0, 0, 0), VerticalAlignment = VerticalAlignment.Center,
        Background = new SolidColorBrush(Color.FromArgb(0x33, 0xFF, 0x00, 0x33)), Visibility = Visibility.Collapsed,
    };
    private readonly DispatcherTimer _refresh = new() { Interval = MaxAge };
    private readonly Dictionary<string, ImageSource?> _images = new();
    private List<YouTubeVideo> _videos = new();
    private Dictionary<string, string> _avatars = new();
    private string? _filter;
    private WidgetShape? _shape;
    private string _mode = "";
    private double _width;
    private DateTime _loadedAt = DateTime.MinValue;
    private DateTimeOffset? _lastSeen;
    private bool _loading;

    public YouTubeWidget(WidgetInstance instance)
    {
        _instance = instance;
        _refresh.Tick += async (_, _) => await LoadAsync();
        Parts = new TextParts(instance);
        Parts.Define("title", "Titre", new TextDefaults(GlassTheme.HeaderSize + 1, FontWeights.SemiBold));
        Parts.Define("video", "Titre des vidéos", new TextDefaults(13, FontWeights.SemiBold));
        Parts.Define("meta", "Chaîne et date", new TextDefaults(GlassTheme.MetaSize, FontWeights.Normal, 0.62));
        _lastSeen = DateTimeOffset.TryParse(_instance.Options.GetValueOrDefault("lastSeen"), CultureInfo.InvariantCulture, DateTimeStyles.None, out var seen) ? seen : null;

        var logo = new Border
        {
            Width = 26, Height = 18, CornerRadius = new CornerRadius(5), Margin = new Thickness(0, 0, 8, 0), Background = new SolidColorBrush(Red),
            Child = new System.Windows.Shapes.Path { Data = System.Windows.Media.Geometry.Parse("M0,0 L7,4.5 L0,9 Z"), Fill = Brushes.White, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center },
        };
        var header = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(2, 0, 0, 10) };
        header.Children.Add(logo);
        var title = Parts.Create("title", "YouTube");
        title.VerticalAlignment = VerticalAlignment.Center;
        header.Children.Add(title);
        header.Children.Add(_newBadge);

        var root = new DockPanel();
        DockPanel.SetDock(header, Dock.Top);
        DockPanel.SetDock(_chips, Dock.Top);
        root.Children.Add(header);
        root.Children.Add(_chips);
        root.Children.Add(_content);
        _content.SizeChanged += (_, e) =>
        {
            if (!e.WidthChanged || Math.Abs(e.NewSize.Width - _width) < 40) return; // nouvelle colonne possible
            _width = e.NewSize.Width;
            Render();
        };
        View = root;
        if (Inputs.Count == 0) Empty(); else Message("Chargement…");
    }

    public event Action? Changed;
    public FrameworkElement View { get; }
    public TextParts Parts { get; }

    private List<string> Inputs => (_instance.Options.GetValueOrDefault("channels") ?? "")
        .Split('\n', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries).ToList();
    private int Count => int.TryParse(_instance.Options.GetValueOrDefault("count"), NumberStyles.Integer, CultureInfo.InvariantCulture, out var n) && n > 0 ? Math.Min(n, 20) : 8;
    private bool OldestFirst => _instance.Options.GetValueOrDefault("sort") == "oldest";

    public async void Resume()
    {
        _refresh.Start();
        if (DateTime.Now - _loadedAt > MaxAge) await LoadAsync();
    }

    public void Pause()
    {
        _refresh.Stop();
        if (_videos.Count == 0) return;
        // fin de visite : ce qui a ete vu n'est plus « nouveau » la prochaine fois
        _instance.Options["lastSeen"] = DateTimeOffset.Now.ToString("o", CultureInfo.InvariantCulture);
        Changed?.Invoke();
    }

    public async void ApplyOptions()
    {
        _loadedAt = DateTime.MinValue;
        _mode = "";
        await LoadAsync();
    }

    public void SetShape(WidgetShape shape)
    {
        _shape = shape;
        if (YouTubeModes.Resolve(_instance.Options.GetValueOrDefault("mode"), shape) != _mode) Render();
    }

    public FrameworkElement? CreateSettingsView()
    {
        var panel = new StackPanel { Width = 340 };
        panel.Children.Add(new TextBlock { Text = "Chaînes (une par ligne : lien, @nom ou identifiant)", Foreground = Brushes.Gainsboro, TextWrapping = TextWrapping.Wrap });
        var box = new TextBox { Text = string.Join("\n", Inputs), AcceptsReturn = true, Height = 110, TextWrapping = TextWrapping.NoWrap, VerticalScrollBarVisibility = ScrollBarVisibility.Auto, Margin = new Thickness(0, 4, 0, 0) };
        box.TextChanged += (_, _) => _instance.Options["channels"] = box.Text;
        panel.Children.Add(box);
        panel.Children.Add(new TextBlock { Text = "Présentation", Foreground = Brushes.Gainsboro, Margin = new Thickness(0, 10, 0, 2) });
        var mode = new ComboBox();
        var current = _instance.Options.GetValueOrDefault("mode") ?? "auto";
        foreach (var (modeId, name) in YouTubeModes.All)
        {
            var item = new ComboBoxItem { Content = name, Tag = modeId };
            mode.Items.Add(item);
            if (modeId == current) mode.SelectedItem = item;
        }
        if (mode.SelectedItem == null) mode.SelectedIndex = 0;
        mode.SelectionChanged += (_, _) => _instance.Options["mode"] = (string)((ComboBoxItem)mode.SelectedItem).Tag;
        panel.Children.Add(mode);
        panel.Children.Add(new TextBlock { Text = "Ordre", Foreground = Brushes.Gainsboro, Margin = new Thickness(0, 10, 0, 2) });
        var sort = new ComboBox();
        sort.Items.Add(new ComboBoxItem { Content = "Plus récentes d'abord", Tag = "recent" });
        sort.Items.Add(new ComboBoxItem { Content = "Plus anciennes d'abord", Tag = "oldest" });
        sort.SelectedIndex = OldestFirst ? 1 : 0;
        sort.SelectionChanged += (_, _) => _instance.Options["sort"] = (string)((ComboBoxItem)sort.SelectedItem).Tag;
        panel.Children.Add(sort);
        panel.Children.Add(new TextBlock { Text = "Nombre de vidéos (1 à 20)", Foreground = Brushes.Gainsboro, Margin = new Thickness(0, 10, 0, 2) });
        var count = new TextBox { Text = Count.ToString(CultureInfo.InvariantCulture), Width = 60, HorizontalAlignment = HorizontalAlignment.Left };
        count.TextChanged += (_, _) => _instance.Options["count"] = count.Text.Trim();
        panel.Children.Add(count);
        panel.Children.Add(Browsers.Picker(_instance));
        return panel;
    }

    private async Task LoadAsync()
    {
        if (_loading) return;
        var inputs = Inputs;
        if (inputs.Count == 0) { Empty(); return; }
        _loading = true;
        try
        {
            var ids = ReadMap("ids");
            var avatars = ReadMap("avatars");
            var changed = false;
            var channels = new List<string>();
            foreach (var input in inputs)
            {
                var (id, page) = YouTubeApi.Classify(input);
                if (id == null && page != null && !ids.TryGetValue(input, out id))
                {
                    // une seule lecture de la page : identifiant et photo de la chaine
                    (id, var avatar) = await SafeReadPage(page);
                    if (id != null) { ids[input] = id; changed = true; }
                    if (id != null && avatar != null) avatars[id] = avatar;
                }
                if (id == null) continue;
                channels.Add(id);
                if (!avatars.ContainsKey(id) && (await SafeReadPage("https://www.youtube.com/channel/" + id)).avatar is { } a)
                {
                    avatars[id] = a;
                    changed = true;
                }
            }
            if (changed)
            {
                _instance.Options["ids"] = JsonSerializer.Serialize(ids);
                _instance.Options["avatars"] = JsonSerializer.Serialize(avatars);
                Changed?.Invoke(); // chaine trouvee une fois : plus besoin de relire sa page
            }
            if (channels.Count == 0) { Message("Chaîne introuvable"); return; }

            var feeds = await Task.WhenAll(channels.Distinct().Select(async id =>
            {
                try { return await YouTubeApi.FeedAsync(id); }
                catch (Exception) { return new List<YouTubeVideo>(); } // une chaine en erreur n'empeche pas les autres
            }));
            var videos = YouTubeApi.Merge(feeds, 60); // tout garder : le filtre par chaine choisit ensuite
            if (videos.Count == 0) { Message("YouTube indisponible"); return; }
            _loadedAt = DateTime.Now;
            _videos = videos;
            _avatars = avatars;
            if (_filter != null && _videos.All(v => v.ChannelId != _filter)) _filter = null;
            Render();
        }
        catch (Exception) { Message("YouTube indisponible"); }
        finally { _loading = false; }
    }

    private static async Task<(string? id, string? avatar)> SafeReadPage(string page)
    {
        try { return await YouTubeApi.ReadChannelPageAsync(page); }
        catch (Exception) { return (null, null); }
    }

    private Dictionary<string, string> ReadMap(string key)
    {
        try { return JsonSerializer.Deserialize<Dictionary<string, string>>(_instance.Options.GetValueOrDefault(key) ?? "{}") ?? new(); }
        catch (JsonException) { return new(); }
    }

    private void Empty()
    {
        _chips.Visibility = Visibility.Collapsed;
        _newBadge.Visibility = Visibility.Collapsed;
        _content.Child = WidgetUi.EmptyState("video", "Aucune chaîne suivie", "Clic droit › Réglages pour ajouter tes chaînes");
    }

    private void Message(string text)
    {
        Parts.Forget("video");
        Parts.Forget("meta");
        _chips.Visibility = Visibility.Collapsed;
        var t = WidgetUi.Text(text, GlassTheme.SecondarySize, 0.7);
        t.Margin = new Thickness(4);
        _content.Child = t;
    }

    // ---------- affichage ----------

    private void Render()
    {
        _mode = YouTubeModes.Resolve(_instance.Options.GetValueOrDefault("mode"), _shape);
        if (_videos.Count == 0) return;
        Parts.Forget("video");
        Parts.Forget("meta");
        var now = DateTimeOffset.Now;
        var newCount = _videos.Count(v => YouTubeModes.IsNew(v.Published, _lastSeen, now));
        _newBadge.Child = new TextBlock { Text = newCount == 1 ? "1 nouvelle" : $"{newCount} nouvelles", FontSize = GlassTheme.MetaSize, FontWeight = FontWeights.SemiBold, Foreground = new SolidColorBrush(Color.FromRgb(0xFF, 0x8A, 0x9E)) };
        _newBadge.Visibility = newCount > 0 ? Visibility.Visible : Visibility.Collapsed;
        BuildChips();
        var list = YouTubeModes.Select(_videos, _filter, OldestFirst, Count);
        var width = _content.ActualWidth > 0 ? _content.ActualWidth : 420;
        _content.Child = _mode switch
        {
            "list" => Scroll(ListOf(list, now)),
            "featured" => Scroll(Featured(list, now, width)),
            "bento" => Scroll(Bento(list, now)),
            "carousel" => Carousel(list, now),
            _ => Scroll(GridOf(list, now, YouTubeApi.Columns(width))),
        };
        WidgetUi.Recompose(_content);
    }

    /// <summary>Filtre par chaine : « Toutes » puis une puce par chaine (photo + nom), seulement s'il y en a plusieurs.</summary>
    private void BuildChips()
    {
        _chips.Children.Clear();
        var channels = _videos.GroupBy(v => v.ChannelId).Select(g => (id: g.Key, name: g.First().Channel)).ToList();
        _chips.Visibility = channels.Count > 1 ? Visibility.Visible : Visibility.Collapsed;
        if (channels.Count <= 1) return;
        _chips.Children.Add(Chip(null, "Toutes", null));
        foreach (var (id, name) in channels) _chips.Children.Add(Chip(id, name, _avatars.GetValueOrDefault(id)));
    }

    private Border Chip(string? channelId, string name, string? avatarUrl)
    {
        var selected = _filter == channelId;
        var row = new StackPanel { Orientation = Orientation.Horizontal };
        if (avatarUrl != null)
        {
            var avatar = new Border { Width = 20, Height = 20, CornerRadius = new CornerRadius(10), Margin = new Thickness(0, 0, 7, 0) };
            _ = LoadImageAsync(avatarUrl, 40, img => avatar.Background = new ImageBrush(img) { Stretch = Stretch.UniformToFill });
            row.Children.Add(avatar);
        }
        row.Children.Add(new TextBlock { Text = name, FontSize = GlassTheme.SecondarySize + 1, FontWeight = selected ? FontWeights.SemiBold : FontWeights.Normal, VerticalAlignment = VerticalAlignment.Center });
        var chip = new Border
        {
            Child = row, CornerRadius = new CornerRadius(16), Padding = new Thickness(avatarUrl != null ? 6 : 14, 6, 14, 6), Margin = new Thickness(0, 0, 8, 8), Cursor = Cursors.Hand, MinHeight = 32,
            Background = new SolidColorBrush(selected ? Color.FromArgb(0xE6, 0xFF, 0xFF, 0xFF) : Color.FromArgb(0x1F, 0xFF, 0xFF, 0xFF)),
        };
        TextElement.SetForeground(chip, selected ? new SolidColorBrush(Color.FromRgb(0x14, 0x14, 0x18)) : Brushes.White);
        // reagit des l'appui : la carte se tasse un peu quand on clique (effet verre), la puce pouvait glisser sous la souris avant le relachement
        chip.PreviewMouseLeftButtonDown += (_, e) => { e.Handled = true; if (_filter != channelId) { _filter = channelId; Render(); } };
        return chip;
    }

    private static ScrollViewer Scroll(UIElement content) =>
        new() { Content = content, VerticalScrollBarVisibility = ScrollBarVisibility.Hidden, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled, Focusable = false }; // barre grise de Windows cachee : la molette suffit

    private UIElement GridOf(IEnumerable<YouTubeVideo> list, DateTimeOffset now, int columns)
    {
        var grid = new UniformGrid { Columns = columns, VerticalAlignment = VerticalAlignment.Top };
        foreach (var v in list) grid.Children.Add(Card(v, now, big: false));
        return grid;
    }

    private UIElement ListOf(IEnumerable<YouTubeVideo> list, DateTimeOffset now)
    {
        var panel = new StackPanel();
        foreach (var v in list) panel.Children.Add(Row(v, now));
        return panel;
    }

    /// <summary>La plus recente en grand, les suivantes en liste dessous (ou en deux colonnes si large).</summary>
    private UIElement Featured(List<YouTubeVideo> list, DateTimeOffset now, double width)
    {
        var panel = new StackPanel();
        if (list.Count == 0) return panel;
        panel.Children.Add(Card(list[0], now, big: true));
        var rest = list.Skip(1).ToList();
        if (width >= 520) panel.Children.Add(GridOf(rest, now, Math.Max(2, YouTubeApi.Columns(width))));
        else foreach (var v in rest) panel.Children.Add(Row(v, now));
        return panel;
    }

    /// <summary>Bento asymetrique : une grande video sur deux colonnes, deux petites a cote, le reste en grille.</summary>
    private UIElement Bento(List<YouTubeVideo> list, DateTimeOffset now)
    {
        var panel = new StackPanel();
        if (list.Count == 0) return panel;
        var top = new Grid();
        top.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(2, GridUnitType.Star) });
        top.ColumnDefinitions.Add(new ColumnDefinition());
        top.RowDefinitions.Add(new RowDefinition());
        top.RowDefinitions.Add(new RowDefinition());
        var big = Card(list[0], now, big: true);
        Grid.SetRowSpan(big, 2);
        top.Children.Add(big);
        for (var i = 1; i <= 2 && i < list.Count; i++)
        {
            var small = Card(list[i], now, big: false);
            Grid.SetColumn(small, 1);
            Grid.SetRow(small, i - 1);
            top.Children.Add(small);
        }
        panel.Children.Add(top);
        if (list.Count > 3) panel.Children.Add(GridOf(list.Skip(3), now, 3));
        return panel;
    }

    /// <summary>Carrousel horizontal : la molette fait defiler de gauche a droite.</summary>
    private UIElement Carousel(List<YouTubeVideo> list, DateTimeOffset now)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal };
        foreach (var v in list)
        {
            var card = Card(v, now, big: false);
            card.Width = 240;
            row.Children.Add(card);
        }
        var scroll = new ScrollViewer { Content = row, HorizontalScrollBarVisibility = ScrollBarVisibility.Hidden, VerticalScrollBarVisibility = ScrollBarVisibility.Disabled, Focusable = false };
        scroll.PreviewMouseWheel += (_, e) => { scroll.ScrollToHorizontalOffset(scroll.HorizontalOffset - e.Delta); e.Handled = true; };
        return scroll;
    }

    private FrameworkElement Card(YouTubeVideo v, DateTimeOffset now, bool big)
    {
        var zoom = new ScaleTransform(1, 1);
        var image = new Border { RenderTransformOrigin = new Point(0.5, 0.5), RenderTransform = zoom };
        var thumb = new Border { CornerRadius = new CornerRadius(big ? 14 : 12), ClipToBounds = true, Background = new SolidColorBrush(Color.FromArgb(0x22, 0xFF, 0xFF, 0xFF)), Child = image };
        thumb.SizeChanged += (_, e) => { if (e.WidthChanged) thumb.Height = e.NewSize.Width * 9 / 16; };
        _ = LoadImageAsync(big ? v.Thumbnail.Replace("mqdefault", "hqdefault") : v.Thumbnail, big ? 480 : 320,
                           img => image.Background = new ImageBrush(img) { Stretch = Stretch.UniformToFill });
        var media = new Grid();
        media.Children.Add(thumb);
        if (YouTubeModes.IsNew(v.Published, _lastSeen, now)) media.Children.Add(NewTag());

        var avatar = Avatar(v, big ? 30 : 26);
        var title = Parts.Create("video", v.Title);
        title.TextWrapping = TextWrapping.Wrap;
        title.TextTrimming = TextTrimming.CharacterEllipsis;
        if (big) title.FontSize *= 1.3;
        title.MaxHeight = title.FontSize * 2.8; // 2 lignes
        var texts = new StackPanel();
        texts.Children.Add(title);
        var meta = Parts.Create("meta", Meta(v, now));
        meta.TextTrimming = TextTrimming.CharacterEllipsis;
        meta.Margin = new Thickness(0, 2, 0, 0);
        texts.Children.Add(meta);
        var info = new DockPanel { Margin = new Thickness(0, 9, 0, 0) };
        DockPanel.SetDock(avatar, Dock.Left);
        info.Children.Add(avatar);
        info.Children.Add(texts);

        var card = new StackPanel { Margin = new Thickness(6, 0, 6, 16), Background = Brushes.Transparent };
        card.Children.Add(media);
        card.Children.Add(info);
        return Clickable(card, v, zoom);
    }

    private FrameworkElement Row(YouTubeVideo v, DateTimeOffset now)
    {
        var zoom = new ScaleTransform(1, 1);
        var image = new Border { RenderTransformOrigin = new Point(0.5, 0.5), RenderTransform = zoom };
        var thumb = new Border { Width = 128, Height = 72, CornerRadius = new CornerRadius(10), ClipToBounds = true, Margin = new Thickness(0, 0, 12, 0), Background = new SolidColorBrush(Color.FromArgb(0x22, 0xFF, 0xFF, 0xFF)), Child = image };
        _ = LoadImageAsync(v.Thumbnail, 256, img => image.Background = new ImageBrush(img) { Stretch = Stretch.UniformToFill });
        var media = new Grid { VerticalAlignment = VerticalAlignment.Top };
        media.Children.Add(thumb);
        if (YouTubeModes.IsNew(v.Published, _lastSeen, now)) media.Children.Add(NewTag());
        var title = Parts.Create("video", v.Title);
        title.TextWrapping = TextWrapping.Wrap;
        title.TextTrimming = TextTrimming.CharacterEllipsis;
        title.MaxHeight = title.FontSize * 2.8;
        var meta = Parts.Create("meta", $"{v.Channel} · {NotificationFormat.Ago(now, v.Published)}");
        meta.TextTrimming = TextTrimming.CharacterEllipsis;
        meta.Margin = new Thickness(0, 3, 0, 0);
        var texts = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        texts.Children.Add(title);
        texts.Children.Add(meta);
        var row = new DockPanel { Margin = new Thickness(0, 0, 0, 10), Background = Brushes.Transparent };
        DockPanel.SetDock(media, Dock.Left);
        row.Children.Add(media);
        row.Children.Add(texts);
        return Clickable(row, v, zoom);
    }

    /// <summary>Survol : la miniature grossit un peu ; clic : ouvre la video dans le navigateur choisi.</summary>
    private FrameworkElement Clickable(FrameworkElement element, YouTubeVideo v, ScaleTransform zoom)
    {
        element.Cursor = Cursors.Hand;
        element.ToolTip = v.Title;
        void Zoom(double to)
        {
            if (!GlassTheme.Animations) return;
            var a = new DoubleAnimation(to, TimeSpan.FromMilliseconds(180)) { EasingFunction = new QuadraticEase { EasingMode = EasingMode.EaseOut } };
            zoom.BeginAnimation(ScaleTransform.ScaleXProperty, a);
            zoom.BeginAnimation(ScaleTransform.ScaleYProperty, a);
        }
        element.MouseEnter += (_, _) => Zoom(1.05);
        element.MouseLeave += (_, _) => Zoom(1);
        element.MouseLeftButtonDown += (_, e) => e.Handled = true; // ne pas deplacer le widget
        element.MouseLeftButtonUp += (_, e) =>
        {
            e.Handled = true;
            try
            {
                Browsers.Open(v.Url, _instance.Options.GetValueOrDefault(Browsers.Option));
                (Window.GetWindow(View) as Hub.Windows.HubWindow)?.CloseHub();
            }
            catch (Exception) { element.ToolTip = "Impossible d'ouvrir la vidéo"; }
        };
        return element;
    }

    private Border Avatar(YouTubeVideo v, double size)
    {
        var avatar = new Border
        {
            Width = size, Height = size, CornerRadius = new CornerRadius(size / 2), Margin = new Thickness(0, 1, 10, 0), VerticalAlignment = VerticalAlignment.Top,
            Background = new SolidColorBrush(Color.FromArgb(0x33, 0xFF, 0xFF, 0xFF)),
        };
        if (_avatars.GetValueOrDefault(v.ChannelId) is { } url) _ = LoadImageAsync(url, (int)size * 2, img => avatar.Background = new ImageBrush(img) { Stretch = Stretch.UniformToFill });
        return avatar;
    }

    private static string Meta(YouTubeVideo v, DateTimeOffset now) =>
        v.Views > 0 ? $"{v.Channel} · {YouTubeApi.FormatViews(v.Views)} · {NotificationFormat.Ago(now, v.Published)}" : $"{v.Channel} · {NotificationFormat.Ago(now, v.Published)}";

    private static Border NewTag() => new()
    {
        HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(7),
        CornerRadius = new CornerRadius(5), Padding = new Thickness(6, 1, 6, 2), Background = new SolidColorBrush(Red),
        Child = new TextBlock { Text = "NOUVEAU", FontSize = 9.5, FontWeight = FontWeights.Bold, Foreground = Brushes.White },
    };

    private async Task LoadImageAsync(string url, int width, Action<ImageSource> apply)
    {
        if (!_images.TryGetValue(url, out var img))
        {
            img = await WidgetHttp.ImageAsync(url, width);
            if (_images.Count > 120) _images.Clear(); // les vieilles images ne s'accumulent pas
            _images[url] = img;
        }
        if (img != null) apply(img);
    }
}
