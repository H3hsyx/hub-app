using System.Diagnostics;
using System.Globalization;
using System.Net;
using System.Net.Http;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Threading;
using Hub.Core;
using Hub.Windows;

namespace Hub.Widgets;

public sealed record TwitchStream(string Login, string Name, string Game, string Title, int Viewers, string Thumbnail);

/// <summary>
/// Qui est en live parmi les chaines choisies, via l'API officielle de Twitch.
/// Demande un « Client ID » et un « Client Secret » crees par l'utilisateur sur dev.twitch.tv.
/// </summary>
public static class TwitchApi
{
    private static readonly Regex LoginRegex = new("^[a-z0-9_]{3,25}$");

    public static (string token, int expiresIn)? ParseToken(string json)
    {
        try
        {
            using var doc = JsonDocument.Parse(json);
            var r = doc.RootElement;
            return (r.GetProperty("access_token").GetString() ?? "", r.GetProperty("expires_in").GetInt32());
        }
        catch (Exception e) when (e is JsonException or KeyNotFoundException or InvalidOperationException) { return null; }
    }

    public static List<TwitchStream> ParseStreams(string json)
    {
        try
        {
            using var doc = JsonDocument.Parse(json);
            if (!doc.RootElement.TryGetProperty("data", out var data) || data.ValueKind != JsonValueKind.Array) return new();
            return data.EnumerateArray().Select(s => new TwitchStream(
                s.GetProperty("user_login").GetString() ?? "",
                s.GetProperty("user_name").GetString() ?? "",
                s.TryGetProperty("game_name", out var g) ? g.GetString() ?? "" : "",
                s.TryGetProperty("title", out var t) ? t.GetString() ?? "" : "",
                s.TryGetProperty("viewer_count", out var v) ? v.GetInt32() : 0,
                (s.TryGetProperty("thumbnail_url", out var th) ? th.GetString() ?? "" : "").Replace("{width}", "320").Replace("{height}", "180")))
                .ToList();
        }
        catch (Exception e) when (e is JsonException or KeyNotFoundException or InvalidOperationException) { return new(); }
    }

    /// <summary>« ZeratoR » ou « https://www.twitch.tv/zerator » -> « zerator » ; null si ce n'est pas un nom de chaine.</summary>
    public static string? Login(string input)
    {
        var s = input.Trim();
        if (s.Contains("twitch.tv/", StringComparison.OrdinalIgnoreCase))
        {
            if (!s.Contains("://")) s = "https://" + s;
            if (!Uri.TryCreate(s, UriKind.Absolute, out var u) || !u.Host.EndsWith("twitch.tv", StringComparison.OrdinalIgnoreCase)) return null;
            s = u.AbsolutePath.Split('/', StringSplitOptions.RemoveEmptyEntries).FirstOrDefault() ?? "";
        }
        else if (s.Contains('/') || s.Contains(':')) return null; // une adresse d'un autre site
        s = s.ToLowerInvariant();
        return LoginRegex.IsMatch(s) ? s : null;
    }

    public static string Viewers(int n) => n switch
    {
        >= 1_000_000 => (n / 1_000_000.0).ToString("0.#", CultureInfo.GetCultureInfo("fr-FR")) + " M",
        >= 1_000 => (n / 1_000.0).ToString("0.#", CultureInfo.GetCultureInfo("fr-FR")) + " k",
        _ => n.ToString(CultureInfo.InvariantCulture),
    };

    public static async Task<(string token, int expiresIn)?> TokenAsync(string clientId, string secret)
    {
        using var res = await WidgetHttp.Client.PostAsync("https://id.twitch.tv/oauth2/token",
            new FormUrlEncodedContent(new Dictionary<string, string> { ["client_id"] = clientId, ["client_secret"] = secret, ["grant_type"] = "client_credentials" }));
        return res.IsSuccessStatusCode ? ParseToken(await res.Content.ReadAsStringAsync()) : null;
    }

    /// <summary>Lives en cours ; null si le jeton n'est plus valable (401).</summary>
    public static async Task<List<TwitchStream>?> StreamsAsync(string clientId, string token, IEnumerable<string> logins)
    {
        var query = string.Join("&", logins.Take(100).Select(l => "user_login=" + Uri.EscapeDataString(l)));
        using var req = new HttpRequestMessage(HttpMethod.Get, "https://api.twitch.tv/helix/streams?first=100&" + query);
        req.Headers.Add("Client-Id", clientId);
        req.Headers.Add("Authorization", "Bearer " + token);
        using var res = await WidgetHttp.Client.SendAsync(req);
        if (res.StatusCode == HttpStatusCode.Unauthorized) return null;
        res.EnsureSuccessStatusCode();
        return ParseStreams(await res.Content.ReadAsStringAsync());
    }

    /// <summary>Photo de profil de chaque chaine (login -> adresse) ; seulement les images servies par Twitch.</summary>
    public static Dictionary<string, string> ParseUsers(string json)
    {
        var result = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        try
        {
            using var doc = JsonDocument.Parse(json);
            if (!doc.RootElement.TryGetProperty("data", out var data) || data.ValueKind != JsonValueKind.Array) return result;
            foreach (var u in data.EnumerateArray())
            {
                var login = u.TryGetProperty("login", out var l) ? l.GetString() : null;
                var url = u.TryGetProperty("profile_image_url", out var i) ? i.GetString() : null;
                if (login != null && url != null && url.StartsWith("https://static-cdn.jtvnw.net/", StringComparison.Ordinal)) result[login] = url;
            }
        }
        catch (Exception e) when (e is JsonException or InvalidOperationException) { }
        return result;
    }

    public static async Task<Dictionary<string, string>> UsersAsync(string clientId, string token, IEnumerable<string> logins)
    {
        var query = string.Join("&", logins.Take(100).Select(l => "login=" + Uri.EscapeDataString(l)));
        using var req = new HttpRequestMessage(HttpMethod.Get, "https://api.twitch.tv/helix/users?" + query);
        req.Headers.Add("Client-Id", clientId);
        req.Headers.Add("Authorization", "Bearer " + token);
        using var res = await WidgetHttp.Client.SendAsync(req);
        return res.IsSuccessStatusCode ? ParseUsers(await res.Content.ReadAsStringAsync()) : new();
    }
}


/// <summary>Choix de presentation et navigation du carrousel Twitch (logique pure, testee).</summary>
public static class TwitchLayout
{
    /// <summary>« list » si la carte est petite, « banner » si c'est un bandeau, sinon le stream principal en grand.</summary>
    public static string Resolve(WidgetShape? shape) =>
        shape is { Size: WidgetSizeClass.Compact } ? "list" : shape is { Banner: true } ? "banner" : "center";

    /// <summary>Stream suivant / precedent dans le carrousel, en boucle.</summary>
    public static int Cycle(int index, int delta, int count) => count <= 0 ? 0 : ((index + delta) % count + count) % count;
}

/// <summary>
/// Centre de suivi Twitch : le live principal en grand (16:9, EN DIRECT, spectateurs), carrousel quand plusieurs
/// streamers sont en direct, les autres en avatars, etat soigne quand personne n'est en ligne.
/// </summary>
public sealed class TwitchWidget : IWidget, IWidgetAdaptive
{
    private static readonly Color Live = Color.FromRgb(0xEB, 0x04, 0x00);
    private static readonly Color Purple = Color.FromRgb(0x91, 0x46, 0xFF);
    private readonly WidgetInstance _instance;
    private readonly Decorator _content = new();
    private readonly DispatcherTimer _refresh = new() { Interval = TimeSpan.FromMinutes(2) };
    private readonly Dictionary<string, ImageSource?> _images = new();
    private readonly Dictionary<string, string> _avatars = new(StringComparer.OrdinalIgnoreCase);
    private List<TwitchStream> _live = new();
    private List<string> _logins = new();
    private string? _featured; // login du live mis en avant
    private WidgetShape? _shape;
    private string _layout = "";
    private string? _token;
    private DateTime _tokenExpires = DateTime.MinValue;
    private bool _loading, _loaded;

    public TwitchWidget(WidgetInstance instance)
    {
        _instance = instance;
        _refresh.Tick += async (_, _) => await LoadAsync();
        Parts = new TextParts(instance);
        Parts.Define("title", "Titre", new TextDefaults(GlassTheme.HeaderSize + 1, FontWeights.SemiBold));
        Parts.Define("channel", "Chaînes", new TextDefaults(GlassTheme.SecondarySize, FontWeights.Normal, 0.75));
        Parts.Define("stream", "Titre du live", new TextDefaults(13, FontWeights.SemiBold));
        Parts.Define("meta", "Jeu", new TextDefaults(GlassTheme.MetaSize, FontWeights.Normal, 0.62));

        var logo = new Border
        {
            Width = 22, Height = 22, CornerRadius = new CornerRadius(6), Margin = new Thickness(0, 0, 8, 0), Background = new SolidColorBrush(Purple),
            Child = Icons.Shape("live", 14, Brushes.White),
        };
        var header = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(2, 0, 0, 12) };
        header.Children.Add(logo);
        var title = Parts.Create("title", "Twitch");
        title.VerticalAlignment = VerticalAlignment.Center;
        header.Children.Add(title);

        var root = new DockPanel();
        DockPanel.SetDock(header, Dock.Top);
        root.Children.Add(header);
        root.Children.Add(_content);
        View = root;
        if (Ready) Message("Chargement…"); else Empty();
    }

    public FrameworkElement View { get; }
    public TextParts Parts { get; }

    private List<string> Logins => (_instance.Options.GetValueOrDefault("channels") ?? "")
        .Split('\n', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries)
        .Select(TwitchApi.Login).OfType<string>().Distinct().ToList();
    private string ClientId => (_instance.Options.GetValueOrDefault("clientId") ?? "").Trim();
    private string ClientSecret => Secret.Unprotect(_instance.Options.GetValueOrDefault("secret"));
    private bool Ready => Logins.Count > 0 && ClientId.Length > 0 && ClientSecret.Length > 0;

    public async void Resume()
    {
        _refresh.Start();
        await LoadAsync();
    }

    public void Pause() => _refresh.Stop();

    public async void ApplyOptions()
    {
        _token = null; // les codes ont pu changer
        _avatars.Clear();
        await LoadAsync();
    }

    public void SetShape(WidgetShape shape)
    {
        _shape = shape;
        if (_loaded && (TwitchLayout.Resolve(shape) != _layout || _layout == "banner")) Render(); // bandeau : la miniature suit la nouvelle hauteur
    }

    public FrameworkElement? CreateSettingsView()
    {
        var panel = new StackPanel();
        void Label(string t, double top = 10) => panel.Children.Add(new TextBlock { Text = t, Foreground = Brushes.Gainsboro, TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, top, 0, 2) });

        Label("Chaînes (une par ligne : nom ou lien twitch.tv)", 0);
        var channels = new TextBox { Text = string.Join("\n", (_instance.Options.GetValueOrDefault("channels") ?? "").Split('\n', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries)), AcceptsReturn = true, Height = 90, VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
        channels.TextChanged += (_, _) => _instance.Options["channels"] = channels.Text;
        panel.Children.Add(channels);

        Label("Client ID");
        var id = new TextBox { Text = ClientId };
        id.TextChanged += (_, _) => _instance.Options["clientId"] = id.Text.Trim();
        panel.Children.Add(id);

        Label("Client Secret (chiffré avec ton compte Windows)");
        var secret = new PasswordBox { Password = ClientSecret, Background = new SolidColorBrush(Color.FromRgb(0x20, 0x20, 0x26)), Foreground = Brushes.White, BorderThickness = new Thickness(0), Padding = new Thickness(8, 6, 8, 6) };
        secret.PasswordChanged += (_, _) => _instance.Options["secret"] = Secret.Protect(secret.Password.Trim());
        panel.Children.Add(secret);

        Label("Pour obtenir ces deux codes : sur dev.twitch.tv/console/apps, « Enregistrer votre application », " +
              "URL de redirection http://localhost, catégorie « Application Integration », puis « Nouveau secret ».", 10);
        var open = new Button { Content = "Ouvrir dev.twitch.tv", HorizontalAlignment = HorizontalAlignment.Left, Padding = new Thickness(0, 4, 0, 4) };
        open.Click += (_, _) => { try { Process.Start(new ProcessStartInfo("https://dev.twitch.tv/console/apps") { UseShellExecute = true })?.Dispose(); } catch (Exception) { } };
        panel.Children.Add(open);
        panel.Children.Add(Browsers.Picker(_instance));
        return panel;
    }

    private async Task LoadAsync()
    {
        if (_loading) return;
        if (!Ready) { Empty(); return; }
        _loading = true;
        try
        {
            var logins = Logins;
            List<TwitchStream>? live = null;
            for (var attempt = 0; attempt < 2 && live == null; attempt++)
            {
                if (_token == null || DateTime.Now >= _tokenExpires)
                {
                    var t = await TwitchApi.TokenAsync(ClientId, ClientSecret);
                    if (t == null) { Message("Codes Twitch refusés : vérifie le Client ID et le Secret"); return; }
                    _token = t.Value.token;
                    _tokenExpires = DateTime.Now.AddSeconds(t.Value.expiresIn - 60);
                }
                live = await TwitchApi.StreamsAsync(ClientId, _token, logins);
                if (live == null) _token = null; // jeton expire : on en redemande un, une fois
            }
            // photos : lues une fois par chaine, puis gardees
            var missing = logins.Where(l => !_avatars.ContainsKey(l)).ToList();
            if (missing.Count > 0 && _token != null)
            {
                try { foreach (var kv in await TwitchApi.UsersAsync(ClientId, _token, missing)) _avatars[kv.Key] = kv.Value; }
                catch (Exception) { } // sans photos, l'affichage marche quand meme
            }
            _live = (live ?? new()).OrderByDescending(s => s.Viewers).ToList();
            _logins = logins;
            if (_featured == null || _live.All(s => !Same(s.Login, _featured))) _featured = _live.FirstOrDefault()?.Login;
            _loaded = true;
            Render();
        }
        catch (Exception) { Message("Twitch indisponible"); }
        finally { _loading = false; }
    }

    private void Empty() =>
        _content.Child = WidgetUi.EmptyState("live", "Twitch n'est pas configuré", "Clic droit › Réglages pour ajouter tes chaînes et ton Client ID");

    private void Message(string text)
    {
        var t = WidgetUi.Text(text, GlassTheme.SecondarySize, 0.7);
        t.TextWrapping = TextWrapping.Wrap;
        t.Margin = new Thickness(4);
        _content.Child = t;
    }

    private static bool Same(string a, string? b) => string.Equals(a, b, StringComparison.OrdinalIgnoreCase);
    private List<string> Offline => _logins.Where(l => _live.All(s => !Same(s.Login, l))).ToList();

    // ---------- affichage ----------

    private void Render()
    {
        foreach (var p in new[] { "channel", "stream", "meta" }) Parts.Forget(p);
        _layout = TwitchLayout.Resolve(_shape);
        _content.Child = _live.Count == 0 ? NobodyLive() : _layout switch
        {
            "list" => Scroll(ListLayout()),
            "banner" => BannerLayout(),
            _ => Scroll(CenterLayout()),
        };
        WidgetUi.Recompose(_content);
    }

    private static ScrollViewer Scroll(UIElement content) =>
        new() { Content = content, VerticalScrollBarVisibility = ScrollBarVisibility.Hidden, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled, Focusable = false };

    private TwitchStream Featured => _live.FirstOrDefault(s => Same(s.Login, _featured)) ?? _live[0];

    /// <summary>Stream principal en pleine largeur, puis les autres lives en avatars, puis les chaines hors ligne.</summary>
    private UIElement CenterLayout()
    {
        var s = Featured;
        var panel = new StackPanel();
        panel.Children.Add(Thumbnail(s, carousel: _live.Count > 1));
        panel.Children.Add(Info(s, avatarSize: 42, titleScale: 1.15, top: 12));
        var others = _live.Where(o => !Same(o.Login, s.Login)).ToList();
        if (others.Count > 0)
        {
            panel.Children.Add(Caption("Aussi en direct", 16));
            var row = new WrapPanel();
            foreach (var o in others) row.Children.Add(LiveAvatar(o));
            panel.Children.Add(row);
        }
        AddOffline(panel);
        return panel;
    }

    /// <summary>Petite carte : une ligne par live (photo, nom, jeu, spectateurs), puis les hors ligne.</summary>
    private UIElement ListLayout()
    {
        var panel = new StackPanel();
        foreach (var s in _live)
        {
            var avatar = Avatar(s.Login, 34, live: true);
            avatar.Margin = new Thickness(0, 0, 10, 0);
            var name = Parts.Create("stream", s.Name);
            name.TextTrimming = TextTrimming.CharacterEllipsis;
            var game = Parts.Create("meta", s.Game);
            game.TextTrimming = TextTrimming.CharacterEllipsis;
            var texts = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            texts.Children.Add(name); texts.Children.Add(game);
            var viewers = new TextBlock { Text = TwitchApi.Viewers(s.Viewers), FontSize = GlassTheme.MetaSize, Opacity = 0.8, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(8, 0, 0, 0) };
            var dot = new System.Windows.Shapes.Ellipse { Width = 7, Height = 7, Fill = new SolidColorBrush(Live), VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(8, 0, 0, 0) };
            var row = new DockPanel { Margin = new Thickness(0, 0, 0, 10) };
            DockPanel.SetDock(avatar, Dock.Left);
            DockPanel.SetDock(viewers, Dock.Right); DockPanel.SetDock(dot, Dock.Right);
            row.Children.Add(avatar); row.Children.Add(viewers); row.Children.Add(dot); row.Children.Add(texts);
            panel.Children.Add(Clickable(row, s.Login, s.Title));
        }
        AddOffline(panel);
        return panel;
    }

    /// <summary>Bandeau : miniature a gauche, infos au milieu, autres lives a droite.</summary>
    private UIElement BannerLayout()
    {
        var s = Featured;
        var grid = new Grid();
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var thumb = Thumbnail(s, carousel: _live.Count > 1);
        thumb.VerticalAlignment = VerticalAlignment.Top;
        // bandeau : la miniature suit la hauteur disponible (16:9), sinon elle depasse en bas
        var height = _content.ActualHeight > 40 ? _content.ActualHeight : 220;
        thumb.Width = Math.Min(height * 16 / 9, Math.Max(200, (_content.ActualWidth > 0 ? _content.ActualWidth : 900) * 0.5));
        grid.Children.Add(thumb);
        var info = Info(s, avatarSize: 38, titleScale: 1.1, top: 0);
        info.Margin = new Thickness(16, 0, 12, 0);
        Grid.SetColumn(info, 1);
        grid.Children.Add(info);
        var others = new WrapPanel { Orientation = Orientation.Vertical, MaxHeight = _content.ActualHeight > 40 ? _content.ActualHeight : 220 };
        foreach (var o in _live.Where(o => !Same(o.Login, s.Login))) others.Children.Add(LiveAvatar(o));
        foreach (var l in Offline) others.Children.Add(OfflineAvatar(l));
        Grid.SetColumn(others, 2);
        grid.Children.Add(others);
        return grid;
    }

    /// <summary>Personne en direct : un etat calme avec les photos des chaines suivies, pas un message d'erreur.</summary>
    private UIElement NobodyLive()
    {
        var panel = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        panel.Children.Add(WidgetUi.EmptyState("live", "Personne n'est en direct",
            _logins.Count == 1 ? "Ta chaîne est hors ligne" : $"Tes {_logins.Count} chaînes sont hors ligne"));
        var row = new WrapPanel { HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(0, 4, 0, 0) };
        foreach (var l in _logins) row.Children.Add(OfflineAvatar(l));
        panel.Children.Add(row);
        return Scroll(panel);
    }

    private void AddOffline(StackPanel panel)
    {
        var offline = Offline;
        if (offline.Count == 0) return;
        panel.Children.Add(Caption("Hors ligne", 14));
        var row = new WrapPanel();
        foreach (var l in offline) row.Children.Add(OfflineAvatar(l));
        panel.Children.Add(row);
    }

    /// <summary>Miniature 16:9 avec EN DIRECT et spectateurs ; avec plusieurs lives : fleches, points et molette.</summary>
    private FrameworkElement Thumbnail(TwitchStream s, bool carousel)
    {
        var zoom = new ScaleTransform(1, 1);
        var image = new Border { RenderTransformOrigin = new Point(0.5, 0.5), RenderTransform = zoom };
        var thumb = new Border { CornerRadius = new CornerRadius(14), ClipToBounds = true, Background = new SolidColorBrush(Color.FromArgb(0x22, 0xFF, 0xFF, 0xFF)), Child = image };
        // la miniature d'un live change : nouvelle adresse a chaque mise a jour
        _ = LoadImageAsync(s.Thumbnail.Replace("320x180", "640x360") + "?t=" + DateTime.Now.ToString("HHmm", CultureInfo.InvariantCulture), 640,
                           img => image.Background = new ImageBrush(img) { Stretch = Stretch.UniformToFill });
        var media = new Grid();
        media.SizeChanged += (_, e) => { if (e.WidthChanged) thumb.Height = e.NewSize.Width * 9 / 16; };
        media.Children.Add(Clickable(new Grid { Children = { thumb } }, s.Login, s.Title, zoom));
        media.Children.Add(Badge("EN DIRECT", new SolidColorBrush(Live), HorizontalAlignment.Left, VerticalAlignment.Top));
        media.Children.Add(Badge($"{TwitchApi.Viewers(s.Viewers)} spectateurs", new SolidColorBrush(Color.FromArgb(0xB8, 0, 0, 0)), HorizontalAlignment.Left, VerticalAlignment.Bottom));
        if (!carousel) return media;

        media.Children.Add(Arrow("chevronLeft", HorizontalAlignment.Left, -1));
        media.Children.Add(Arrow("chevronRight", HorizontalAlignment.Right, +1));
        var dots = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Bottom, Margin = new Thickness(10), IsHitTestVisible = false };
        foreach (var o in _live)
        {
            var on = Same(o.Login, s.Login);
            dots.Children.Add(new Border { Width = on ? 14 : 6, Height = 6, CornerRadius = new CornerRadius(3), Margin = new Thickness(2, 0, 2, 0), Background = new SolidColorBrush(Color.FromArgb(on ? (byte)0xF0 : (byte)0x80, 0xFF, 0xFF, 0xFF)) });
        }
        media.Children.Add(dots);
        media.PreviewMouseWheel += (_, e) => { e.Handled = true; Move(e.Delta > 0 ? -1 : 1); };
        return media;
    }

    private void Move(int delta)
    {
        var index = _live.FindIndex(s => Same(s.Login, _featured));
        _featured = _live[TwitchLayout.Cycle(Math.Max(0, index), delta, _live.Count)].Login;
        Render();
    }

    private Button Arrow(string icon, HorizontalAlignment side, int delta)
    {
        var b = new Button
        {
            Width = 32, Height = 32, HorizontalAlignment = side, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(8), Cursor = Cursors.Hand, Focusable = false,
            ToolTip = delta < 0 ? "Live précédent" : "Live suivant",
            Template = RoundTemplate(), Content = Icons.Shape(icon, 14, Brushes.White),
        };
        b.PreviewMouseLeftButtonDown += (_, e) => { e.Handled = true; Move(delta); };
        return b;
    }

    private static ControlTemplate RoundTemplate()
    {
        var circle = new FrameworkElementFactory(typeof(Border));
        circle.SetValue(Border.BackgroundProperty, new SolidColorBrush(Color.FromArgb(0x99, 0x10, 0x10, 0x14)));
        circle.SetValue(Border.CornerRadiusProperty, new CornerRadius(16));
        var content = new FrameworkElementFactory(typeof(ContentPresenter));
        content.SetValue(FrameworkElement.HorizontalAlignmentProperty, HorizontalAlignment.Center);
        content.SetValue(FrameworkElement.VerticalAlignmentProperty, VerticalAlignment.Center);
        circle.AppendChild(content);
        return new ControlTemplate(typeof(Button)) { VisualTree = circle };
    }

    /// <summary>Photo du streamer, son nom en evidence, le titre du live et le jeu.</summary>
    private FrameworkElement Info(TwitchStream s, double avatarSize, double titleScale, double top)
    {
        var avatar = Avatar(s.Login, avatarSize, live: true);
        avatar.Margin = new Thickness(0, 2, 12, 0);
        var name = Parts.Create("channel", s.Name);
        name.FontWeight = FontWeights.SemiBold;
        name.FontSize = 15;
        name.Opacity = 1;
        var title = Parts.Create("stream", s.Title);
        title.TextWrapping = TextWrapping.Wrap;
        title.TextTrimming = TextTrimming.CharacterEllipsis;
        title.FontSize *= titleScale;
        title.MaxHeight = title.FontSize * 2.8;
        title.Margin = new Thickness(0, 2, 0, 4);
        var game = new Border
        {
            HorizontalAlignment = HorizontalAlignment.Left, CornerRadius = new CornerRadius(8), Padding = new Thickness(8, 2, 8, 3),
            Background = new SolidColorBrush(Color.FromArgb(0x2E, 0x91, 0x46, 0xFF)), Child = Parts.Create("meta", s.Game.Length > 0 ? s.Game : "Discussion"),
        };
        var texts = new StackPanel();
        texts.Children.Add(name); texts.Children.Add(title); texts.Children.Add(game);
        var info = new DockPanel { Margin = new Thickness(0, top, 0, 0) };
        DockPanel.SetDock(avatar, Dock.Left);
        info.Children.Add(avatar);
        info.Children.Add(texts);
        return info;
    }

    /// <summary>Autre streamer en direct : photo avec anneau rouge ; un clic le met en grand.</summary>
    private FrameworkElement LiveAvatar(TwitchStream s)
    {
        var avatar = Avatar(s.Login, 44, live: true);
        avatar.Margin = new Thickness(0);
        avatar.HorizontalAlignment = HorizontalAlignment.Center;
        var name = new TextBlock { Text = s.Name, FontSize = GlassTheme.MetaSize, HorizontalAlignment = HorizontalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis, MaxWidth = 70, Margin = new Thickness(0, 4, 0, 0) };
        var viewers = new TextBlock { Text = TwitchApi.Viewers(s.Viewers), FontSize = 10, Opacity = 0.6, HorizontalAlignment = HorizontalAlignment.Center };
        var stack = new StackPanel { Width = 74, Margin = new Thickness(0, 0, 6, 6), Background = Brushes.Transparent, Cursor = Cursors.Hand, ToolTip = $"{s.Name} · {s.Game}\n{s.Title}" };
        stack.Children.Add(avatar); stack.Children.Add(name); stack.Children.Add(viewers);
        stack.PreviewMouseLeftButtonDown += (_, e) => { e.Handled = true; _featured = s.Login; Render(); };
        return stack;
    }

    private FrameworkElement OfflineAvatar(string login)
    {
        var avatar = Avatar(login, 34, live: false);
        avatar.Margin = new Thickness(0);
        avatar.HorizontalAlignment = HorizontalAlignment.Center;
        var name = new TextBlock { Text = login, FontSize = GlassTheme.MetaSize, HorizontalAlignment = HorizontalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis, MaxWidth = 64, Margin = new Thickness(0, 4, 0, 0) };
        var stack = new StackPanel { Width = 66, Margin = new Thickness(0, 0, 4, 6), Opacity = 0.5 };
        stack.Children.Add(avatar); stack.Children.Add(name);
        return Clickable(stack, login, "Hors ligne · ouvrir la chaîne");
    }

    private Border Avatar(string login, double size, bool live)
    {
        var avatar = new Border
        {
            Width = size, Height = size, CornerRadius = new CornerRadius(size / 2), Margin = new Thickness(0, 1, 9, 0), VerticalAlignment = VerticalAlignment.Top,
            Background = new SolidColorBrush(Color.FromArgb(0x33, 0xFF, 0xFF, 0xFF)),
            BorderBrush = live ? new SolidColorBrush(Live) : null, BorderThickness = new Thickness(live ? 2 : 0), // anneau rouge : en live
        };
        if (_avatars.TryGetValue(login, out var url))
            _ = LoadImageAsync(url, (int)(size * 2), img => avatar.Background = new ImageBrush(img) { Stretch = Stretch.UniformToFill });
        return avatar;
    }

    private static Border Badge(string text, Brush background, HorizontalAlignment h, VerticalAlignment v) => new()
    {
        Background = background, CornerRadius = new CornerRadius(5), Padding = new Thickness(6, 2, 6, 2), Margin = new Thickness(10),
        HorizontalAlignment = h, VerticalAlignment = v, IsHitTestVisible = false,
        Child = new TextBlock { Text = text, Foreground = Brushes.White, FontSize = 10.5, FontWeight = FontWeights.SemiBold },
    };

    private static TextBlock Caption(string text, double top) => new()
    {
        Text = text.ToUpperInvariant(), FontSize = GlassTheme.MetaSize, FontWeight = FontWeights.SemiBold, Opacity = 0.55, Margin = new Thickness(0, top, 0, 8),
    };

    /// <summary>Clic : ouvre la chaine dans le navigateur choisi. Survol : la miniature grossit un peu.</summary>
    private FrameworkElement Clickable(Panel element, string login, string tooltip, ScaleTransform? zoom = null)
    {
        var url = "https://www.twitch.tv/" + login;
        element.Background = Brushes.Transparent;
        element.Cursor = Cursors.Hand;
        element.ToolTip = tooltip;
        if (zoom != null)
        {
            void Zoom(double to)
            {
                if (!GlassTheme.Animations) return;
                var a = new DoubleAnimation(to, TimeSpan.FromMilliseconds(180)) { EasingFunction = new QuadraticEase { EasingMode = EasingMode.EaseOut } };
                zoom.BeginAnimation(ScaleTransform.ScaleXProperty, a);
                zoom.BeginAnimation(ScaleTransform.ScaleYProperty, a);
            }
            element.MouseEnter += (_, _) => Zoom(1.04);
            element.MouseLeave += (_, _) => Zoom(1);
        }
        element.MouseLeftButtonDown += (_, e) => e.Handled = true; // ne pas deplacer le widget
        element.MouseLeftButtonUp += (_, e) =>
        {
            e.Handled = true;
            try
            {
                Browsers.Open(url, _instance.Options.GetValueOrDefault(Browsers.Option));
                (Window.GetWindow(View) as Hub.Windows.HubWindow)?.CloseHub();
            }
            catch (Exception) { element.ToolTip = "Impossible d'ouvrir la chaîne"; }
        };
        return element;
    }

    private async Task LoadImageAsync(string url, int width, Action<ImageSource> apply)
    {
        if (!_images.TryGetValue(url, out var img))
        {
            img = await WidgetHttp.ImageAsync(url, width);
            if (_images.Count > 60) _images.Clear(); // les vieilles miniatures ne s'accumulent pas
            _images[url] = img;
        }
        if (img != null) apply(img);
    }
}
