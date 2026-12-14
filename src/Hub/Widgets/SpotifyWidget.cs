using System.IO;
using Path = System.Windows.Shapes.Path;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Imaging;
using System.Windows.Shapes;
using System.Windows.Threading;
using Hub.Core;
using Hub.Windows;
using Windows.Media.Control;

namespace Hub.Widgets;

/// <summary>Presentations du widget Spotify ; « auto » choisit selon la taille de la carte.</summary>
public static class SpotifyModes
{
    public static readonly (string Id, string Name)[] All =
    {
        ("auto", "Automatique (selon la taille)"), ("mini", "Mini lecteur"), ("vinyl", "Vinyle"), ("lyrics", "Paroles"),
        ("stack", "Pochettes empilées"), ("ring", "Anneau de temps"), ("queue", "File d'attente"),
    };

    /// <summary>Presentation reelle : le choix de l'utilisateur, ou en automatique celle qui convient a la forme de la carte.</summary>
    public static string Resolve(string? chosen, WidgetShape? shape)
    {
        if (chosen != null && chosen != "auto" && All.Any(m => m.Id == chosen)) return chosen;
        if (shape is not { } s) return "vinyl";
        if (s.Size == WidgetSizeClass.Compact || s.Banner || (s.Horizontal && s.Size != WidgetSizeClass.Large)) return "mini";
        return "vinyl";
    }
}

/// <summary>
/// Seulement Spotify (pas les videos du navigateur). Plusieurs presentations construites avec les memes elements :
/// mini lecteur, vinyle, paroles, pochettes empilees, anneau de temps, file d'attente.
/// Couleurs du verre globales (jamais celles de la pochette). Tout s'arrete hub ferme.
/// </summary>
public sealed class SpotifyWidget : IWidget, IWidgetVisuals, IWidgetChanged, IWidgetAdaptive, IDisposable
{
    private static readonly Color Green = Color.FromRgb(0x1D, 0xB9, 0x54);
    private static readonly Duration Quick = TimeSpan.FromMilliseconds(360);

    private readonly WidgetInstance _instance;
    private readonly Decorator _root = new();
    private readonly FrameworkElement _header;
    private readonly Border _headerTile;

    // elements partages entre les presentations (detaches puis replaces a chaque changement)
    private readonly Border _cover = new() { Width = 200, Height = 200, CornerRadius = new CornerRadius(18), ClipToBounds = true, RenderTransformOrigin = new Point(0.5, 0.5) };
    private readonly ScaleTransform _coverZoom = new();
    private readonly Border _miniCover = new() { Width = 56, Height = 56, CornerRadius = new CornerRadius(12), ClipToBounds = true };
    private readonly Border _backLeft = Back(-8), _backRight = Back(8);
    private readonly Grid _vinylHost = new() { Width = 192, Height = 192 };
    private readonly Grid _vinyl = new() { RenderTransformOrigin = new Point(0.5, 0.5) };
    private readonly Ellipse _label = new() { Width = 70, Height = 70 };
    private readonly RotateTransform _spin = new();
    private readonly TranslateTransform _slide = new();
    private readonly Ellipse _ringCover = new() { Width = 196, Height = 196 };
    private readonly Path _ringArc = new() { Stroke = Brushes.White, StrokeThickness = 6, StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round };
    private readonly TextBlock _title, _artist, _elapsed, _remaining;
    private readonly GlassProgressBar _bar = new() { Height = 14 };
    private readonly Button _prev, _play, _next;
    private readonly Grid _progressRow = new() { Margin = new Thickness(0, 8, 0, 2) };
    private readonly StackPanel _controls = new() { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center };
    private readonly Grid _lyricsHost = new() { ClipToBounds = true, MinHeight = 90 };
    private readonly StackPanel _lyricsPanel = new();
    private readonly TranslateTransform _lyricsShift = new();
    private readonly StackPanel _queueRows = new();

    private readonly DispatcherTimer _tick = new() { Interval = TimeSpan.FromMilliseconds(250) };
    private readonly DispatcherTimer _queueTimer = new() { Interval = TimeSpan.FromSeconds(20) };
    private readonly DispatcherTimer _idle = new() { Interval = TimeSpan.FromSeconds(2.5) };
    private readonly List<(string key, ImageSource? cover)> _history = new();
    private readonly List<TextBlock> _lyricLines = new();
    private GlobalSystemMediaTransportControlsSessionManager? _manager;
    private GlobalSystemMediaTransportControlsSession? _session;
    private List<LyricLine> _lines = new();
    private List<QueueItem> _upNext = new();
    private ImageSource? _nextCover;
    private SpotifyApi.Tokens? _tokens;
    private WidgetShape? _shape;
    private string _mode = "";
    private bool _showLyrics, _showQueue, _bigLyrics;
    private int _queueMax = 3;
    private string _trackKey = "";
    private ImageSource? _currentCover;
    private int _lyricIndex = int.MinValue, _mediaVersion, _resumeVersion, _spinToken;
    private bool _open, _playing, _spinning, _advancedGraphics = true;

    public SpotifyWidget(WidgetInstance instance)
    {
        _instance = instance;
        Parts = new TextParts(instance);
        _header = Parts.DefineHeader("Spotify", "music", Green, out _, out _headerTile);
        Parts.Define("track", "Morceau", new TextDefaults(19, FontWeights.SemiBold));
        Parts.Define("artist", "Artiste", new TextDefaults(13, FontWeights.Normal, 0.72));
        Parts.Define("times", "Temps", new TextDefaults(11, FontWeights.Medium, 0.75));
        Parts.Define("lyrics", "Paroles", new TextDefaults(17, FontWeights.SemiBold));
        Parts.Define("queue", "À suivre", new TextDefaults(13, FontWeights.SemiBold));
        _title = Parts.Create("track");
        _artist = Parts.Create("artist");
        _elapsed = Parts.Create("times");
        _remaining = Parts.Create("times");
        foreach (var t in new[] { _title, _artist }) t.TextTrimming = TextTrimming.CharacterEllipsis;

        _tick.Tick += (_, _) => UpdateProgress();
        _queueTimer.Tick += async (_, _) => await LoadQueueAsync();
        _idle.Tick += (_, _) => { _idle.Stop(); FadeChrome(false); };
        _bar.EnableSeeking(f => MediaSeek.To(_session, f), f => TextParts.SetText(_elapsed, MediaSeek.Label(_session, f).Split(" / ")[0]));
        _prev = GlassMotion.Button("prev", "Précédent", () => Run(s => s.TrySkipPreviousAsync().AsTask()), false, () => _advancedGraphics);
        _play = GlassMotion.Button("play", "Lecture / pause", () => Run(s => s.TryTogglePlayPauseAsync().AsTask()), true, () => _advancedGraphics);
        _next = GlassMotion.Button("next", "Suivant", () => Run(s => s.TrySkipNextAsync().AsTask()), false, () => _advancedGraphics);
        _controls.Children.Add(_prev); _controls.Children.Add(_play); _controls.Children.Add(_next);

        _progressRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        _progressRow.ColumnDefinitions.Add(new ColumnDefinition());
        _progressRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        _elapsed.Margin = new Thickness(0, 0, 10, 0); _remaining.Margin = new Thickness(10, 0, 0, 0);
        _elapsed.VerticalAlignment = _remaining.VerticalAlignment = VerticalAlignment.Center;
        _elapsed.MinWidth = _remaining.MinWidth = 34;
        _remaining.TextAlignment = TextAlignment.Right;
        Grid.SetColumn(_bar, 1); Grid.SetColumn(_remaining, 2);
        _progressRow.Children.Add(_elapsed); _progressRow.Children.Add(_bar); _progressRow.Children.Add(_remaining);

        _cover.RenderTransform = _coverZoom;
        _cover.Effect = new System.Windows.Media.Effects.DropShadowEffect { BlurRadius = 26, ShadowDepth = 8, Opacity = 0.45 };
        BuildVinyl();
        _lyricsPanel.RenderTransform = _lyricsShift;
        // dans un Canvas : la pile de lignes garde sa hauteur entiere (sinon WPF la coupe avant de la faire glisser)
        var lyricsCanvas = new Canvas();
        lyricsCanvas.Children.Add(_lyricsPanel);
        _lyricsHost.Children.Add(lyricsCanvas);
        // fondu en haut et en bas : les lignes s'effacent au bord au lieu d'etre coupees net
        _lyricsHost.OpacityMask = new LinearGradientBrush(new GradientStopCollection
        {
            new(Colors.Transparent, 0), new(Colors.Black, 0.14), new(Colors.Black, 0.86), new(Colors.Transparent, 1),
        }, new Point(0, 0), new Point(0, 1));
        _lyricsHost.SizeChanged += (_, _) => { _lyricsPanel.Width = _lyricsHost.ActualWidth; HighlightLyric(animate: false); };

        _root.MouseEnter += (_, _) => { _idle.Stop(); FadeChrome(true); };
        _root.MouseLeave += (_, _) => { if (Immersive) _idle.Start(); };
        View = new Border { Child = _root, Background = Brushes.Transparent };
        Rebuild(force: true);
        ShowNothing();
    }

    public event Action? Changed;
    public event Action? AccentChanged { add { } remove { } } // jamais : couleurs globales
    public FrameworkElement View { get; }
    public TextParts Parts { get; }
    public Color? AccentColor => null; // le verre garde ses couleurs globales

    private string ClientId => (_instance.Options.GetValueOrDefault("clientId") ?? "").Trim();
    private string Refresh => Secret.Unprotect(_instance.Options.GetValueOrDefault("refresh"));
    private bool Connected => ClientId.Length > 0 && Refresh.Length > 0;
    private bool Immersive => _instance.Options.GetValueOrDefault("immersive") == "true";

    public static bool IsSpotify(string? appId) => appId?.Contains("spotify", StringComparison.OrdinalIgnoreCase) == true;

    // ---------- cycle de vie ----------

    public async void Resume()
    {
        _open = true;
        var version = ++_resumeVersion;
        try
        {
            _manager ??= await GlobalSystemMediaTransportControlsSessionManager.RequestAsync();
            if (!_open || version != _resumeVersion) return;
            _manager.SessionsChanged -= OnSessionsChanged;
            _manager.SessionsChanged += OnSessionsChanged;
            Attach(FindSpotify());
            _tick.Start();
            FadeChrome(true);
            if (Immersive) _idle.Start();
            if (Connected) { _queueTimer.Start(); await LoadQueueAsync(); }
        }
        catch (Exception) { if (version == _resumeVersion) ShowNothing(); }
    }

    public void Pause()
    {
        _open = false;
        _resumeVersion++;
        _tick.Stop();
        _queueTimer.Stop();
        _idle.Stop();
        StopSpinNow();
        _bar.SetProgress(_bar.Progress, false);
        try { if (_manager != null) _manager.SessionsChanged -= OnSessionsChanged; } catch (Exception) { }
        Attach(null, keepDisplay: true); // plus aucun abonnement hub ferme
    }

    public void Dispose() => Pause();

    public void ApplyOptions()
    {
        _tokens = null;
        _upNext.Clear();
        _nextCover = null;
        Rebuild(force: true);
        FadeChrome(true);
        if (_open && Immersive) _idle.Start(); else _idle.Stop();
        if (_open && Connected) { _queueTimer.Start(); _ = LoadQueueAsync(); } else _queueTimer.Stop();
    }

    public void SetAdvancedGraphics(bool enabled)
    {
        _advancedGraphics = enabled;
        _bar.SetAppearance(null, enabled);
        SetSpinning(_playing && _open);
    }

    public void SetShape(WidgetShape shape)
    {
        _shape = shape;
        Rebuild(force: false);
    }

    // ---------- presentations ----------

    private void Rebuild(bool force)
    {
        var mode = SpotifyModes.Resolve(_instance.Options.GetValueOrDefault("mode"), _shape);
        var large = _shape is { Size: WidgetSizeClass.Large };
        var tall = large || _shape is { Vertical: true };
        var lyrics = mode == "lyrics" || (mode == "vinyl" && tall && !(_shape?.Horizontal ?? false));
        var queue = mode == "queue" || (mode == "vinyl" && tall && Connected);
        if (!force && mode == _mode && lyrics == _showLyrics && queue == _showQueue) return;
        _mode = mode; _showLyrics = lyrics; _showQueue = queue;
        _bigLyrics = mode == "lyrics";
        _queueMax = mode == "queue" ? 7 : 3;

        foreach (var e in new FrameworkElement[] { _header, _cover, _miniCover, _backLeft, _backRight, _vinylHost, _ringCover, _ringArc, _title, _artist, _progressRow, _controls, _lyricsHost, _queueRows })
            Detach(e);
        _root.Child = mode switch
        {
            "mini" => Mini(),
            "lyrics" => LyricsFocus(),
            "stack" => Stack(),
            "ring" => Ring(),
            "queue" => QueueFocus(),
            _ => Vinyl(),
        };
        var small = mode is "mini" or "lyrics" or "queue";
        _play.Width = _play.Height = small ? 40 : 54;
        _prev.Width = _prev.Height = _next.Width = _next.Height = small ? 32 : 42;
        _title.HorizontalAlignment = _artist.HorizontalAlignment = small ? HorizontalAlignment.Left : HorizontalAlignment.Center;
        _title.FontSize = small ? 15 : 19;
        _progressRow.Visibility = mode == "ring" ? Visibility.Collapsed : Visibility.Visible;
        foreach (var line in _lyricLines) line.FontSize = LyricSize;
        _lyricsHost.Visibility = _showLyrics ? Visibility.Visible : Visibility.Collapsed;
        ShowQueue();
        UpdateRing(_bar.Progress);
        HighlightLyric(animate: false);
        WidgetUi.Recompose(View);
    }

    private double LyricSize => Parts.Current("lyrics").Size * (_bigLyrics ? 1.3 : 1);

    /// <summary>Lignes : en-tete, illustration (prend la place libre), titre, artiste, progression, commandes, puis extras.</summary>
    private Grid Column(params (UIElement element, GridLength height)[] rows)
    {
        var grid = new Grid();
        for (var i = 0; i < rows.Length; i++)
        {
            grid.RowDefinitions.Add(new RowDefinition { Height = rows[i].height });
            Grid.SetRow(rows[i].element, i);
            grid.Children.Add(rows[i].element);
        }
        return grid;
    }

    private static Viewbox Art(UIElement content, double maxHeight = 260) =>
        new() { Child = content, Stretch = Stretch.Uniform, StretchDirection = StretchDirection.Both, MaxHeight = maxHeight, Margin = new Thickness(0, 4, 0, 10) };

    private UIElement Texts(double top = 0)
    {
        var panel = new StackPanel { Margin = new Thickness(0, top, 0, 0) };
        panel.Children.Add(_title); panel.Children.Add(_artist);
        return panel;
    }

    private UIElement Vinyl()
    {
        var stage = new Canvas { Width = 420, Height = 210 };
        Place(stage, _vinylHost, 210 - 4, 9);
        Place(stage, _cover, 110, 5);
        _cover.Width = _cover.Height = 200;
        var rows = new List<(UIElement, GridLength)>
        {
            // avec les paroles, l'illustration prend sa taille et les paroles le reste (pas de grand vide entre les deux)
            (_header, GridLength.Auto), (Art(stage), _showLyrics ? GridLength.Auto : new GridLength(1, GridUnitType.Star)), (Texts(), GridLength.Auto),
            (_progressRow, GridLength.Auto), (_controls, GridLength.Auto),
        };
        if (_showLyrics) { _lyricsHost.Margin = new Thickness(0, 14, 0, 0); rows.Add((_lyricsHost, new GridLength(1.1, GridUnitType.Star))); }
        if (_showQueue) { _queueRows.Margin = new Thickness(0, 10, 0, 0); rows.Add((_queueRows, GridLength.Auto)); }
        return Column(rows.ToArray());
    }

    private UIElement Mini()
    {
        _miniCover.Width = _miniCover.Height = 56;
        var top = new DockPanel();
        DockPanel.SetDock(_miniCover, Dock.Left);
        DockPanel.SetDock(_controls, Dock.Right);
        _miniCover.Margin = new Thickness(0, 0, 12, 0);
        _controls.VerticalAlignment = VerticalAlignment.Center;
        top.Children.Add(_miniCover); top.Children.Add(_controls);
        var texts = (StackPanel)Texts();
        texts.VerticalAlignment = VerticalAlignment.Center;
        top.Children.Add(texts);
        var grid = Column((top, GridLength.Auto), (_progressRow, GridLength.Auto));
        grid.VerticalAlignment = VerticalAlignment.Center;
        return grid;
    }

    private UIElement LyricsFocus()
    {
        _miniCover.Width = _miniCover.Height = 46;
        _miniCover.Margin = new Thickness(0, 0, 12, 0);
        var top = new DockPanel { Margin = new Thickness(0, 0, 0, 6) };
        DockPanel.SetDock(_miniCover, Dock.Left);
        top.Children.Add(_miniCover);
        var texts = (StackPanel)Texts();
        texts.VerticalAlignment = VerticalAlignment.Center;
        top.Children.Add(texts);
        _lyricsHost.Margin = new Thickness(0, 6, 0, 6);
        _controls.VerticalAlignment = VerticalAlignment.Top;
        return Column((top, GridLength.Auto), (_lyricsHost, new GridLength(1, GridUnitType.Star)), (_progressRow, GridLength.Auto), (_controls, GridLength.Auto));
    }

    private UIElement Stack()
    {
        // pochettes precedente et suivante glissees derriere la pochette en cours : elles font partie de la pile
        var stage = new Canvas { Width = 420, Height = 236 };
        Place(stage, _backLeft, 52, 38);
        Place(stage, _backRight, 198, 38);
        Place(stage, _cover, 105, 8);
        _cover.Width = _cover.Height = 210;
        return Column((_header, GridLength.Auto), (Art(stage, 280), new GridLength(1, GridUnitType.Star)), (Texts(), GridLength.Auto),
                      (_progressRow, GridLength.Auto), (_controls, GridLength.Auto));
    }

    private UIElement Ring()
    {
        var stage = new Canvas { Width = 240, Height = 240 };
        Place(stage, new Ellipse { Width = 228, Height = 228, Stroke = new SolidColorBrush(Color.FromArgb(0x26, 0xFF, 0xFF, 0xFF)), StrokeThickness = 6 }, 6, 6);
        Place(stage, _ringArc, 0, 0);
        Place(stage, _ringCover, 22, 22);
        var times = new TextBlock { HorizontalAlignment = HorizontalAlignment.Center, Opacity = 0.7, Margin = new Thickness(0, 6, 0, 0) };
        times.SetBinding(TextBlock.TextProperty, new System.Windows.Data.Binding(nameof(TextBlock.Text)) { Source = _elapsed });
        return Column((_header, GridLength.Auto), (Art(stage, 280), new GridLength(1, GridUnitType.Star)), (Texts(4), GridLength.Auto),
                      (times, GridLength.Auto), (_controls, GridLength.Auto));
    }

    private UIElement QueueFocus()
    {
        var mini = (Grid)Mini();
        mini.VerticalAlignment = VerticalAlignment.Top;
        _queueRows.Margin = new Thickness(0, 14, 0, 0);
        return Column((mini, GridLength.Auto), (_queueRows, new GridLength(1, GridUnitType.Star)));
    }

    // ---------- session Spotify ----------

    private GlobalSystemMediaTransportControlsSession? FindSpotify()
    {
        try { return _manager?.GetSessions().FirstOrDefault(s => IsSpotify(s.SourceAppUserModelId)); }
        catch (Exception) { return null; }
    }

    private void OnSessionsChanged(GlobalSystemMediaTransportControlsSessionManager m, SessionsChangedEventArgs e) =>
        View.Dispatcher.InvokeAsync(() => { if (_open) { var s = FindSpotify(); if (s != _session) Attach(s); } });

    private void OnMediaChanged(GlobalSystemMediaTransportControlsSession s, MediaPropertiesChangedEventArgs e) => View.Dispatcher.InvokeAsync(UpdateMedia);
    private void OnPlaybackChanged(GlobalSystemMediaTransportControlsSession s, PlaybackInfoChangedEventArgs e) => View.Dispatcher.InvokeAsync(UpdateProgress);

    private void Attach(GlobalSystemMediaTransportControlsSession? session, bool keepDisplay = false)
    {
        try
        {
            if (_session != null) { _session.MediaPropertiesChanged -= OnMediaChanged; _session.PlaybackInfoChanged -= OnPlaybackChanged; }
        }
        catch (Exception) { }
        _session = session;
        if (_session == null) { if (!keepDisplay) ShowNothing(); return; }
        try
        {
            if (ShellApps.LogoFor(_session.SourceAppUserModelId) is { } logo) // vrai logo de Spotify a la place de la tuile verte
            {
                _headerTile.Background = Brushes.Transparent;
                var image = new Image { Source = logo, Width = 22, Height = 22 };
                RenderOptions.SetBitmapScalingMode(image, BitmapScalingMode.HighQuality);
                _headerTile.Child = image;
            }
        }
        catch (Exception) { }
        try { _session.MediaPropertiesChanged += OnMediaChanged; _session.PlaybackInfoChanged += OnPlaybackChanged; }
        catch (Exception) { _session = null; ShowNothing(); return; }
        UpdateMedia();
        UpdateProgress();
    }

    private async void UpdateMedia()
    {
        var session = _session;
        if (session == null) return;
        var version = ++_mediaVersion;
        try
        {
            var props = await session.TryGetMediaPropertiesAsync();
            if (session != _session || version != _mediaVersion) return;
            var title = string.IsNullOrWhiteSpace(props.Title) ? "Sans titre" : props.Title;
            var artist = props.Artist ?? "";
            var key = title + "\n" + artist;
            if (key == _trackKey) return; // Spotify renvoie parfois les memes infos plusieurs fois
            if (_trackKey.Length > 0) { _history.Add((_trackKey, _currentCover)); if (_history.Count > 10) _history.RemoveAt(0); }
            _trackKey = key;
            TextParts.SetText(_title, title);
            TextParts.SetText(_artist, artist);
            SetButtons(true);

            var img = await CoverAsync(props);
            if (session != _session || version != _mediaVersion) return;
            ShowCover(img);
            UpdateBacks();

            _lines = new();
            _lyricIndex = int.MinValue;
            BuildLyricLines();
            var duration = TimeSpan.Zero;
            try { var t = session.GetTimelineProperties(); duration = t.EndTime - t.StartTime; } catch (Exception) { }
            var lines = await Lyrics.FindAsync(title, artist, duration);
            if (session != _session || version != _mediaVersion) return;
            _lines = lines;
            BuildLyricLines();
            UpdateProgress();
            if (Connected) await LoadQueueAsync();
        }
        catch (Exception) { if (session == _session && version == _mediaVersion) ShowNothing(); }
    }

    private static async Task<ImageSource?> CoverAsync(GlobalSystemMediaTransportControlsSessionMediaProperties props)
    {
        if (props.Thumbnail == null) return null;
        try
        {
            using var ras = await props.Thumbnail.OpenReadAsync();
            using var stream = ras.AsStream();
            var img = new BitmapImage();
            img.BeginInit();
            img.CacheOption = BitmapCacheOption.OnLoad;
            img.DecodePixelWidth = 400;
            img.StreamSource = stream;
            img.EndInit();
            img.Freeze();
            return img;
        }
        catch (Exception) { return null; }
    }

    private void UpdateProgress()
    {
        if (_session == null) return;
        try
        {
            var t = _session.GetTimelineProperties();
            var playing = _session.GetPlaybackInfo().PlaybackStatus == GlobalSystemMediaTransportControlsSessionPlaybackStatus.Playing;
            if (_playing != playing) { _playing = playing; GlassMotion.PlaybackIcon(_play, playing); }
            SetSpinning(playing && _open);
            var pos = t.Position - t.StartTime;
            if (playing && t.LastUpdatedTime > DateTimeOffset.MinValue) pos += DateTimeOffset.Now - t.LastUpdatedTime;
            var end = t.EndTime - t.StartTime;
            if (end > TimeSpan.Zero && pos > end) pos = end;
            var progress = MusicFormat.Progress(pos, end);
            _bar.SetProgress(progress, false);
            UpdateRing(progress);
            if (!_bar.IsDragging)
            {
                TextParts.SetText(_elapsed, end > TimeSpan.Zero ? MusicFormat.Time(pos) : "");
                TextParts.SetText(_remaining, end > TimeSpan.Zero ? "-" + MusicFormat.Time(end - pos) : "");
            }
            var index = Lyrics.IndexAt(_lines, pos);
            if (index != _lyricIndex) { _lyricIndex = index; HighlightLyric(animate: true); }
        }
        catch (Exception) { }
    }

    private async void Run(Func<GlobalSystemMediaTransportControlsSession, Task<bool>> action)
    {
        if (_session == null) return;
        try { await action(_session); } catch (Exception) { }
    }

    // ---------- file d'attente (compte connecte) ----------

    private async Task LoadQueueAsync()
    {
        if (!Connected || !_open) return;
        try
        {
            if (_tokens == null || _tokens.ExpiresAt <= DateTime.UtcNow)
            {
                var fresh = await SpotifyApi.RefreshAsync(ClientId, Refresh);
                if (fresh == null) { _upNext.Clear(); ShowQueue(); return; }
                if (fresh.Refresh is { Length: > 0 } rotated && rotated != Refresh)
                {
                    _instance.Options["refresh"] = Secret.Protect(rotated); // Spotify peut changer le jeton : on garde le nouveau
                    Changed?.Invoke();
                }
                _tokens = fresh;
            }
            _upNext = await SpotifyApi.QueueAsync(_tokens.Access) ?? new();
        }
        catch (Exception) { _upNext.Clear(); }
        _nextCover = _upNext.FirstOrDefault()?.Cover is { } url ? await WidgetHttp.ImageAsync(url, 240) : null;
        ShowQueue();
        UpdateBacks();
    }

    private void ShowQueue()
    {
        _queueRows.Children.Clear();
        Parts.Forget("queue");
        if (_mode == "queue" && _upNext.Count == 0)
        {
            _queueRows.Children.Add(Connected
                ? WidgetUi.EmptyState("music", "Rien à suivre pour l'instant", "Ajoute des morceaux à ta file dans Spotify")
                : WidgetUi.EmptyState("music", "File d'attente indisponible", "Connecte ton compte Spotify dans les réglages du widget"));
            return;
        }
        if (!_showQueue || _upNext.Count == 0) return;
        _queueRows.Children.Add(Caption("À suivre"));
        var shown = _upNext.Take(_queueMax).ToList();
        for (var i = 0; i < shown.Count; i++)
        {
            var item = shown[i];
            var art = new Border { Width = 38, Height = 38, CornerRadius = new CornerRadius(8), Margin = new Thickness(0, 0, 12, 0), Background = EmptyCover() };
            var number = new TextBlock { Text = $"{i + 1:00}", Opacity = 0.45, Width = 26, VerticalAlignment = VerticalAlignment.Center, FontSize = GlassTheme.SecondarySize };
            var name = Parts.Create("queue", item.Title);
            name.TextTrimming = TextTrimming.CharacterEllipsis;
            var who = new TextBlock { Text = item.Artist, Opacity = 0.6, FontSize = GlassTheme.SecondarySize, TextTrimming = TextTrimming.CharacterEllipsis };
            var texts = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            texts.Children.Add(name); texts.Children.Add(who);
            var row = new DockPanel { Margin = new Thickness(0, 4, 0, 4) };
            DockPanel.SetDock(number, Dock.Left); DockPanel.SetDock(art, Dock.Left);
            row.Children.Add(number); row.Children.Add(art); row.Children.Add(texts);
            _queueRows.Children.Add(row);
            if (item.Cover != null) _ = LoadArt(art, item.Cover);
        }
    }

    private static async Task LoadArt(Border art, string url)
    {
        if (await WidgetHttp.ImageAsync(url, 76) is { } img) art.Background = new ImageBrush(img) { Stretch = Stretch.UniformToFill };
    }

    // ---------- pochette, vinyle, anneau ----------

    private void ShowCover(ImageSource? img)
    {
        _currentCover = img;
        Brush brush = img != null ? new ImageBrush(img) { Stretch = Stretch.UniformToFill } : EmptyCover();
        _cover.Background = brush;
        _cover.Child = img == null ? Icons.Shape("music", 52, new SolidColorBrush(Color.FromArgb(0x66, 0xFF, 0xFF, 0xFF))) : null;
        _miniCover.Background = brush;
        _miniCover.Child = img == null ? Icons.Shape("music", 22, new SolidColorBrush(Color.FromArgb(0x66, 0xFF, 0xFF, 0xFF))) : null;
        _label.Fill = img != null ? new ImageBrush(img) { Stretch = Stretch.UniformToFill } : new SolidColorBrush(Color.FromRgb(0x3A, 0x3A, 0x42));
        _ringCover.Fill = img != null ? new ImageBrush(img) { Stretch = Stretch.UniformToFill } : EmptyCover();
        if (GlassTheme.Animations && _advancedGraphics) // nouvelle pochette : arrive en douceur
        {
            var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
            _coverZoom.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(0.93, 1, Quick) { EasingFunction = ease });
            _coverZoom.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(0.93, 1, Quick) { EasingFunction = ease });
            foreach (var e in new UIElement[] { _cover, _miniCover, _ringCover })
                e.BeginAnimation(UIElement.OpacityProperty, new DoubleAnimation(0.25, 1, Quick));
        }
    }

    private void UpdateBacks()
    {
        SetBack(_backLeft, _history.Count > 0 ? _history[^1].cover : null, _history.Count > 0);
        SetBack(_backRight, _nextCover, _upNext.Count > 0);
    }

    private void UpdateRing(double progress)
    {
        if (_mode != "ring") return;
        const double c = 120, r = 114;
        progress = Math.Clamp(progress, 0, 0.9999);
        if (progress <= 0) { _ringArc.Data = null; return; }
        var angle = progress * 2 * Math.PI;
        var end = new Point(c + r * Math.Sin(angle), c - r * Math.Cos(angle));
        var figure = new PathFigure { StartPoint = new Point(c, c - r) };
        figure.Segments.Add(new ArcSegment(end, new Size(r, r), 0, progress > 0.5, SweepDirection.Clockwise, true));
        _ringArc.Data = new PathGeometry(new[] { figure });
    }

    /// <summary>
    /// Le disque accelere en demarrant et ralentit progressivement a la pause, comme une vraie platine.
    /// Il sort un peu de la pochette pendant la lecture.
    /// </summary>
    private void SetSpinning(bool on)
    {
        var animate = _advancedGraphics && GlassTheme.Animations;
        if (!animate) { if (_spinning) StopSpinNow(); _slide.X = on ? 34 : 0; return; }
        if (on == _spinning) return;
        _spinning = on;
        var token = ++_spinToken;
        var angle = _spin.Angle;
        var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
        if (on)
        {
            var start = new DoubleAnimation(angle, angle + 140, TimeSpan.FromSeconds(1.1)) { EasingFunction = new QuadraticEase { EasingMode = EasingMode.EaseIn } };
            start.Completed += (_, _) =>
            {
                if (token != _spinToken) return;
                var from = _spin.Angle;
                _spin.BeginAnimation(RotateTransform.AngleProperty, new DoubleAnimation(from, from + 360, TimeSpan.FromSeconds(3.4)) { RepeatBehavior = RepeatBehavior.Forever });
            };
            _spin.BeginAnimation(RotateTransform.AngleProperty, start);
            _slide.BeginAnimation(TranslateTransform.XProperty, new DoubleAnimation(34, TimeSpan.FromMilliseconds(600)) { EasingFunction = ease });
        }
        else
        {
            _spin.BeginAnimation(RotateTransform.AngleProperty, new DoubleAnimation(angle, angle + 100, TimeSpan.FromSeconds(1.5)) { EasingFunction = ease });
            _slide.BeginAnimation(TranslateTransform.XProperty, new DoubleAnimation(0, TimeSpan.FromMilliseconds(700)) { EasingFunction = ease });
        }
    }

    /// <summary>Arret immediat (hub ferme) : aucune animation ne reste active.</summary>
    private void StopSpinNow()
    {
        _spinning = false;
        _spinToken++;
        var angle = _spin.Angle % 360;
        _spin.BeginAnimation(RotateTransform.AngleProperty, null);
        _spin.Angle = angle;
        var x = _slide.X;
        _slide.BeginAnimation(TranslateTransform.XProperty, null);
        _slide.X = x;
    }

    // ---------- paroles ----------

    private void BuildLyricLines()
    {
        _lyricsPanel.Children.Clear();
        _lyricLines.Clear();
        Parts.Forget("lyrics");
        if (_lines.Count == 0)
        {
            if (_mode == "lyrics")
                _lyricsPanel.Children.Add(WidgetUi.EmptyState("note", _trackKey.Length == 0 ? "Pas de musique en cours" : "Pas de paroles synchronisées pour ce morceau"));
            _lyricsShift.BeginAnimation(TranslateTransform.YProperty, null);
            _lyricsShift.Y = 0;
            _lyricsHost.Visibility = _showLyrics && (_mode == "lyrics") ? Visibility.Visible : Visibility.Collapsed;
            return;
        }
        _lyricsHost.Visibility = _showLyrics ? Visibility.Visible : Visibility.Collapsed;
        foreach (var l in _lines)
        {
            var line = Parts.Create("lyrics", l.Text.Length > 0 ? l.Text : "♪");
            line.TextWrapping = TextWrapping.Wrap;
            line.FontSize = LyricSize;
            line.Margin = new Thickness(0, 5, 0, 5);
            line.Opacity = 0.3;
            line.RenderTransformOrigin = new Point(0, 0.5);
            line.RenderTransform = new ScaleTransform(0.94, 0.94);
            _lyricLines.Add(line);
            _lyricsPanel.Children.Add(line);
        }
        _lyricsPanel.UpdateLayout();
        HighlightLyric(animate: false);
    }

    /// <summary>Ligne chantee en evidence, les autres s'estompent avec la distance ; le texte glisse pour la garder en vue.</summary>
    private void HighlightLyric(bool animate)
    {
        if (_lyricLines.Count == 0 || !_showLyrics) return;
        animate &= GlassTheme.Animations && _advancedGraphics;
        for (var i = 0; i < _lyricLines.Count; i++)
        {
            var d = _lyricIndex < 0 ? i + 1 : Math.Abs(i - _lyricIndex);
            var opacity = d == 0 ? 1 : Math.Max(0.12, 0.6 - 0.16 * (d - 1));
            var scale = d == 0 ? 1 : 0.94;
            var line = _lyricLines[i];
            var st = (ScaleTransform)line.RenderTransform;
            if (animate)
            {
                line.BeginAnimation(UIElement.OpacityProperty, new DoubleAnimation(opacity, Quick));
                st.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(scale, Quick));
                st.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(scale, Quick));
            }
            else
            {
                line.BeginAnimation(UIElement.OpacityProperty, null); line.Opacity = opacity;
                st.BeginAnimation(ScaleTransform.ScaleXProperty, null); st.BeginAnimation(ScaleTransform.ScaleYProperty, null);
                st.ScaleX = st.ScaleY = scale;
            }
        }
        var current = _lyricLines[Math.Clamp(_lyricIndex, 0, _lyricLines.Count - 1)];
        var top = current.TranslatePoint(new Point(0, 0), _lyricsPanel).Y;
        var target = _lyricIndex < 0 ? _lyricsHost.ActualHeight * 0.35 : _lyricsHost.ActualHeight * 0.35 - top - current.ActualHeight / 2;
        if (animate) _lyricsShift.BeginAnimation(TranslateTransform.YProperty, new DoubleAnimation(target, TimeSpan.FromMilliseconds(420)) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut } });
        else { _lyricsShift.BeginAnimation(TranslateTransform.YProperty, null); _lyricsShift.Y = target; }
    }

    // ---------- etats ----------

    private void ShowNothing()
    {
        _trackKey = "";
        TextParts.SetText(_title, "Spotify n'est pas ouvert");
        TextParts.SetText(_artist, "Lance une musique dans Spotify");
        TextParts.SetText(_elapsed, "");
        TextParts.SetText(_remaining, "");
        ShowCover(null);
        _playing = false;
        GlassMotion.PlaybackIcon(_play, false);
        SetSpinning(false);
        _bar.SetProgress(0, false);
        UpdateRing(0);
        _bar.SetAppearance(null, _advancedGraphics);
        _lines = new();
        _lyricIndex = int.MinValue;
        BuildLyricLines();
        _history.Clear();
        UpdateBacks();
        SetButtons(false);
    }

    private void SetButtons(bool enabled)
    {
        foreach (var b in new[] { _prev, _play, _next }) { b.IsEnabled = enabled; b.Opacity = enabled ? 1 : 0.45; }
    }

    /// <summary>Mode immersif : commandes et progression s'effacent quand la souris quitte le widget.</summary>
    private void FadeChrome(bool visible)
    {
        var target = visible || !Immersive ? 1.0 : 0.0;
        var animate = GlassTheme.Animations;
        GlassMotion.Fade(_controls, target, animate);
        GlassMotion.Fade(_progressRow, target, animate);
        _controls.IsHitTestVisible = _progressRow.IsHitTestVisible = target > 0;
    }

    private void BuildVinyl()
    {
        _vinyl.RenderTransform = _spin;
        _vinyl.Children.Add(new Ellipse
        {
            Fill = new RadialGradientBrush(Color.FromRgb(0x26, 0x26, 0x2B), Color.FromRgb(0x09, 0x09, 0x0B)),
            Stroke = new SolidColorBrush(Color.FromArgb(0x38, 0xFF, 0xFF, 0xFF)), StrokeThickness = 1,
        });
        for (var d = 192 - 14.0; d > 84; d -= 8) // sillons
            _vinyl.Children.Add(new Ellipse { Width = d, Height = d, Stroke = new SolidColorBrush(Color.FromArgb(0x18, 0xFF, 0xFF, 0xFF)), StrokeThickness = 0.8 });
        _vinyl.Children.Add(_label);
        _vinyl.Children.Add(new Ellipse { Width = 8, Height = 8, Fill = new SolidColorBrush(Color.FromRgb(0x10, 0x10, 0x12)) });
        _vinylHost.RenderTransform = _slide;
        _vinylHost.Children.Add(_vinyl);
        _vinylHost.Children.Add(new Ellipse // reflet fixe : ne tourne pas avec le disque
        {
            Fill = new LinearGradientBrush(Color.FromArgb(0x22, 0xFF, 0xFF, 0xFF), Color.FromArgb(0, 0xFF, 0xFF, 0xFF), 60), IsHitTestVisible = false,
        });
    }

    private static Border Back(double angle) => new()
    {
        Width = 170, Height = 170, CornerRadius = new CornerRadius(16), ClipToBounds = true, Opacity = 0,
        RenderTransformOrigin = new Point(0.5, 0.5), RenderTransform = new RotateTransform(angle),
        BorderBrush = new SolidColorBrush(Color.FromArgb(0x26, 0xFF, 0xFF, 0xFF)), BorderThickness = new Thickness(1),
    };

    private static void SetBack(Border back, ImageSource? img, bool visible)
    {
        back.Background = img != null ? new ImageBrush(img) { Stretch = Stretch.UniformToFill } : EmptyCover();
        back.Child = img == null && visible ? Icons.Shape("music", 30, new SolidColorBrush(Color.FromArgb(0x55, 0xFF, 0xFF, 0xFF))) : null;
        back.Opacity = visible ? 0.55 : 0;
    }

    private static TextBlock Caption(string text) => new()
    {
        Text = text.ToUpperInvariant(), FontSize = GlassTheme.MetaSize, FontWeight = FontWeights.SemiBold, Opacity = 0.55, Margin = new Thickness(0, 0, 0, 6),
    };

    private static void Place(Canvas canvas, UIElement e, double x, double y) { Canvas.SetLeft(e, x); Canvas.SetTop(e, y); canvas.Children.Add(e); }

    private static void Detach(FrameworkElement e)
    {
        switch (e.Parent)
        {
            case Panel p: p.Children.Remove(e); break;
            case Decorator d: d.Child = null; break;
            case ContentControl c: c.Content = null; break;
        }
    }

    private static Brush EmptyCover() => new LinearGradientBrush(Color.FromArgb(42, 255, 255, 255), Color.FromArgb(10, 255, 255, 255), 45);

    // ---------- reglages ----------

    public FrameworkElement? CreateSettingsView()
    {
        var panel = new StackPanel { Width = 360 };
        panel.Children.Add(new TextBlock { Text = "Présentation", Foreground = Brushes.Gainsboro });
        var mode = new ComboBox { Margin = new Thickness(0, 2, 0, 8) };
        var current = _instance.Options.GetValueOrDefault("mode") ?? "auto";
        foreach (var (modeId, name) in SpotifyModes.All)
        {
            var item = new ComboBoxItem { Content = name, Tag = modeId };
            mode.Items.Add(item);
            if (modeId == current) mode.SelectedItem = item;
        }
        if (mode.SelectedItem == null) mode.SelectedIndex = 0;
        mode.SelectionChanged += (_, _) => _instance.Options["mode"] = (string)((ComboBoxItem)mode.SelectedItem).Tag;
        panel.Children.Add(mode);
        var immersive = new CheckBox { Content = "Mode immersif (les commandes s'effacent, reviennent au survol)", IsChecked = Immersive, Margin = new Thickness(0, 0, 0, 14) };
        immersive.Click += (_, _) => _instance.Options["immersive"] = immersive.IsChecked == true ? "true" : "false";
        panel.Children.Add(immersive);

        panel.Children.Add(new TextBlock
        {
            Text = "Le widget marche sans compte : pochette, paroles et commandes. Pour voir la file « À suivre », connecte ton compte :",
            TextWrapping = TextWrapping.Wrap, Foreground = Brushes.Gainsboro, Margin = new Thickness(0, 0, 0, 8),
        });
        panel.Children.Add(new TextBlock
        {
            Text = "1. Crée une appli sur developer.spotify.com (Dashboard › Create app).\n2. Mets cette adresse dans « Redirect URIs » :\n     " + SpotifyApi.RedirectUri +
                   "\n3. Coche « Web API », enregistre, puis copie le Client ID ici.",
            TextWrapping = TextWrapping.Wrap, Foreground = Brushes.Gray, FontSize = 12, Margin = new Thickness(0, 0, 0, 8),
        });
        var open = new Button { Content = "Ouvrir developer.spotify.com", HorizontalAlignment = HorizontalAlignment.Left, Padding = new Thickness(8, 3, 8, 3), Margin = new Thickness(0, 0, 0, 8) };
        open.Click += (_, _) => { try { Browsers.Open("https://developer.spotify.com/dashboard", null); } catch (Exception) { } };
        panel.Children.Add(open);
        panel.Children.Add(new TextBlock { Text = "Client ID", Foreground = Brushes.Gainsboro });
        var id = new TextBox { Text = ClientId, Margin = new Thickness(0, 2, 0, 8) };
        id.TextChanged += (_, _) => _instance.Options["clientId"] = id.Text.Trim();
        panel.Children.Add(id);
        var status = new TextBlock { Foreground = Brushes.Gray, TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 6, 0, 0) };
        void ShowStatus() => status.Text = Refresh.Length > 0 ? "Compte connecté." : "Compte non connecté.";
        ShowStatus();
        var login = new Button { Content = "Se connecter à Spotify", Padding = new Thickness(10, 4, 10, 4), Margin = new Thickness(0, 0, 8, 0) };
        login.Click += async (_, _) =>
        {
            if (ClientId.Length == 0) { status.Text = "Colle d'abord le Client ID."; return; }
            login.IsEnabled = false;
            status.Text = "Autorise le hub dans la page qui vient de s'ouvrir…";
            var tokens = await SpotifyApi.LoginAsync(ClientId, _instance.Options.GetValueOrDefault(Browsers.Option));
            login.IsEnabled = true;
            if (tokens?.Refresh is not { Length: > 0 } refresh) { status.Text = "Connexion impossible : vérifie le Client ID et l'adresse de retour, puis réessaie."; return; }
            _instance.Options["refresh"] = Secret.Protect(refresh);
            status.Text = "Connecté. Clique sur Enregistrer.";
        };
        var logout = new Button { Content = "Se déconnecter", Padding = new Thickness(10, 4, 10, 4) };
        logout.Click += (_, _) => { _instance.Options.Remove("refresh"); ShowStatus(); };
        var row = new StackPanel { Orientation = Orientation.Horizontal };
        row.Children.Add(login); row.Children.Add(logout);
        panel.Children.Add(row);
        panel.Children.Add(status);
        return panel;
    }
}
