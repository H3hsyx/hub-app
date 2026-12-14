using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using Hub.Core;
using Hub.Windows;
using Windows.Media.Control;

namespace Hub.Widgets;

public static class MusicFormat
{
    public static string Time(TimeSpan t)
    {
        var s = Math.Max(0, (long)t.TotalSeconds);
        return s >= 3600 ? $"{s / 3600}:{s / 60 % 60:00}:{s % 60:00}" : $"{s / 60}:{s % 60:00}";
    }

    public static double Progress(TimeSpan pos, TimeSpan end) =>
        end <= TimeSpan.Zero ? 0 : Math.Clamp(pos.TotalSeconds / end.TotalSeconds, 0, 1);
}

/// <summary>Avancer ou reculer dans le morceau d'une session multimedia (barre cliquable).</summary>
internal static class MediaSeek
{
    public static async void To(GlobalSystemMediaTransportControlsSession? session, double fraction)
    {
        if (session == null) return;
        try
        {
            var t = session.GetTimelineProperties();
            var end = t.EndTime - t.StartTime;
            if (end <= TimeSpan.Zero) return;
            await session.TryChangePlaybackPositionAsync((t.StartTime + TimeSpan.FromTicks((long)(end.Ticks * Math.Clamp(fraction, 0, 1)))).Ticks);
        }
        catch (Exception) { } // lecteur qui refuse ou vient de se fermer
    }

    /// <summary>« 1:23 / 4:05 » a l'endroit vise pendant le glisser.</summary>
    public static string Label(GlobalSystemMediaTransportControlsSession? session, double fraction)
    {
        try
        {
            if (session == null) return "";
            var t = session.GetTimelineProperties();
            var end = t.EndTime - t.StartTime;
            return end > TimeSpan.Zero ? $"{MusicFormat.Time(end * fraction)} / {MusicFormat.Time(end)}" : "";
        }
        catch (Exception) { return ""; }
    }
}

/// <summary>
/// Ce qui joue dans Windows (Spotify, YouTube dans le navigateur…), via les commandes multimedia du systeme.
/// Abonnements et minuterie seulement hub ouvert ; les API WinRT ne sont chargees que si ce widget est pose.
/// </summary>
public sealed class MusicWidget : IWidget, IWidgetVisuals, IDisposable
{
    private readonly Border _cover = new()
    {
        Width = 64, Height = 64, CornerRadius = new CornerRadius(15), Margin = new Thickness(0, 0, 14, 0),
        BorderBrush = new LinearGradientBrush(Color.FromArgb(73, 255, 255, 255), Color.FromArgb(14, 255, 255, 255), 125),
        BorderThickness = new Thickness(1),
    };
    private readonly TextBlock _title, _artist, _times;
    private readonly Image _appLogo = new() { Width = 14, Height = 14, Margin = new Thickness(0, 0, 6, 0), VerticalAlignment = VerticalAlignment.Center, Visibility = Visibility.Collapsed };
    private readonly GlassProgressBar _bar = new() { Height = 12, Margin = new Thickness(0, 0, 11, 0) };
    private readonly AudioVisualizer _visualizer = new() { Visibility = Visibility.Collapsed };
    private readonly Button _prev, _play, _next;
    private readonly DispatcherTimer _tick = new() { Interval = TimeSpan.FromSeconds(1) };
    private GlobalSystemMediaTransportControlsSessionManager? _manager;
    private GlobalSystemMediaTransportControlsSession? _session;
    private bool _open;
    private bool _advancedGraphics = true;
    private bool _playing;
    private bool _hovered;
    private int _resumeVersion;
    private int _mediaVersion;

    public MusicWidget(WidgetInstance instance)
    {
        Parts = new TextParts(instance);
        Parts.Define("title", "Titre", new TextDefaults(10, FontWeights.SemiBold, 0.72, Upper: true));
        var header = Parts.Create("title", "Musique");
        header.Margin = new Thickness(0, 0, 0, 2);
        Parts.Define("track", "Morceau", new TextDefaults(22, FontWeights.SemiBold));
        Parts.Define("artist", "Artiste", new TextDefaults(12, FontWeights.Normal, 0.82));
        Parts.Define("times", "Temps", new TextDefaults(10, FontWeights.Medium, 0.86));
        _title = Parts.Create("track");
        _artist = Parts.Create("artist");
        _times = Parts.Create("times");
        _tick.Tick += (_, _) => UpdateProgress();
        _bar.EnableSeeking(f => MediaSeek.To(_session, f), f => TextParts.SetText(_times, MediaSeek.Label(_session, f)));
        _prev = GlassMotion.Button("prev", "Précédent", () => Run(s => s.TrySkipPreviousAsync().AsTask()), false, () => _advancedGraphics);
        _play = GlassMotion.Button("play", "Lecture / pause", () => Run(s => s.TryTogglePlayPauseAsync().AsTask()), true, () => _advancedGraphics);
        _next = GlassMotion.Button("next", "Suivant", () => Run(s => s.TrySkipNextAsync().AsTask()), false, () => _advancedGraphics);

        var texts = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        var headerRow = new StackPanel { Orientation = Orientation.Horizontal, Margin = header.Margin };
        header.Margin = new Thickness(0);
        header.VerticalAlignment = VerticalAlignment.Center;
        headerRow.Children.Add(_appLogo); // logo de l'appli qui joue (Spotify, navigateur…)
        headerRow.Children.Add(header);
        texts.Children.Add(headerRow);
        texts.Children.Add(_title);
        texts.Children.Add(_artist);
        _artist.Margin = new Thickness(0, 1, 0, 0);
        var top = new DockPanel { VerticalAlignment = VerticalAlignment.Center };
        DockPanel.SetDock(_cover, Dock.Left);
        top.Children.Add(_cover);
        top.Children.Add(texts);

        var timeline = new DockPanel { Margin = new Thickness(1, 2, 0, 2), MinHeight = 16 };
        _times.VerticalAlignment = VerticalAlignment.Center;
        DockPanel.SetDock(_times, Dock.Right);
        timeline.Children.Add(_times);
        timeline.Children.Add(_bar);

        var buttons = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center };
        buttons.Children.Add(_prev);
        buttons.Children.Add(_play);
        buttons.Children.Add(_next);

        var footer = new Grid();
        footer.Children.Add(buttons);
        _visualizer.HorizontalAlignment = HorizontalAlignment.Right;
        _visualizer.Margin = new Thickness(0, 0, 3, 0);
        footer.Children.Add(_visualizer);

        var root = new Grid { Background = Brushes.Transparent, MinHeight = 124 };
        root.RowDefinitions.Add(new RowDefinition());
        root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        root.Children.Add(top);
        Grid.SetRow(timeline, 1);
        root.Children.Add(timeline);
        Grid.SetRow(footer, 2);
        root.Children.Add(footer);
        View = new ScrollViewer
        {
            Content = root, VerticalScrollBarVisibility = ScrollBarVisibility.Auto, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
            VerticalContentAlignment = VerticalAlignment.Stretch, Focusable = false,
        };
        View.SizeChanged += (_, _) =>
        {
            var compact = View.ActualHeight < 155;
            var narrow = View.ActualWidth < 215;
            _cover.Width = _cover.Height = narrow ? 55 : compact ? 64 : 82;
            _play.Width = _play.Height = compact ? 44 : 52;
            _prev.Width = _prev.Height = _next.Width = _next.Height = compact ? 36 : 42;
            UpdateVisualizer();
        };
        View.MouseEnter += (_, _) => { _hovered = true; RevealControls(); };
        View.MouseLeave += (_, _) => { _hovered = false; RevealControls(); };
        View.IsKeyboardFocusWithinChanged += (_, _) => RevealControls();
        ShowNothing();
    }

    public FrameworkElement View { get; }
    public TextParts Parts { get; }
    public Color? AccentColor { get; private set; }
    public event Action? AccentChanged;
    public FrameworkElement? CreateSettingsView() => null;
    public void ApplyOptions() { }

    public void SetAdvancedGraphics(bool enabled)
    {
        if (_advancedGraphics == enabled) return;
        _advancedGraphics = enabled;
        _bar.SetAppearance(null, _advancedGraphics);
        UpdateVisualizer();
        RevealControls();
    }

    private void RevealControls()
    {
        var opacity = !_prev.IsEnabled ? 0.4 : _hovered || View.IsKeyboardFocusWithin || !_advancedGraphics ? 1 : 0.65;
        GlassMotion.Fade(_prev, opacity, _advancedGraphics);
        GlassMotion.Fade(_next, opacity, _advancedGraphics);
    }

    private void UpdateVisualizer()
    {
        var visible = _advancedGraphics && Hub.Windows.GlassTheme.Animations && _open && _playing && View.ActualWidth >= 240;
        _visualizer.Visibility = visible ? Visibility.Visible : Visibility.Collapsed;
        _visualizer.SetRunning(visible);
    }

    public async void Resume()
    {
        _open = true;
        var version = ++_resumeVersion;
        try
        {
            _manager ??= await GlobalSystemMediaTransportControlsSessionManager.RequestAsync();
            if (!_open || version != _resumeVersion) return;
            _manager.CurrentSessionChanged -= OnSessionChanged;
            _manager.CurrentSessionChanged += OnSessionChanged;
            Attach(_manager.GetCurrentSession());
            _tick.Start();
        }
        catch (Exception) { if (version == _resumeVersion) ShowNothing(); }
    }

    public void Pause()
    {
        _open = false;
        _resumeVersion++;
        _tick.Stop();
        UpdateVisualizer();
        _bar.SetProgress(_bar.Progress, false);
        // un lecteur qui vient de planter peut faire echouer le desabonnement : ne jamais bloquer la fermeture du hub
        try { if (_manager != null) _manager.CurrentSessionChanged -= OnSessionChanged; } catch (Exception) { }
        Attach(null); // plus aucun abonnement hub ferme
    }

    // les evenements WinRT arrivent hors du fil de l'interface
    private void OnSessionChanged(GlobalSystemMediaTransportControlsSessionManager m, CurrentSessionChangedEventArgs e) =>
        View.Dispatcher.InvokeAsync(() =>
        {
            if (!_open) return;
            try { Attach(m.GetCurrentSession()); } catch (Exception) { Attach(null); }
        });

    private void OnMediaChanged(GlobalSystemMediaTransportControlsSession s, MediaPropertiesChangedEventArgs e) =>
        View.Dispatcher.InvokeAsync(UpdateMedia);

    private void OnPlaybackChanged(GlobalSystemMediaTransportControlsSession s, PlaybackInfoChangedEventArgs e) =>
        View.Dispatcher.InvokeAsync(UpdateProgress);

    private void Attach(GlobalSystemMediaTransportControlsSession? session)
    {
        try
        {
            if (_session != null)
            {
                _session.MediaPropertiesChanged -= OnMediaChanged;
                _session.PlaybackInfoChanged -= OnPlaybackChanged;
            }
        }
        catch (Exception) { } // session d'un lecteur mort
        _session = session;
        ShowAppLogo();
        if (_session == null) { ShowNothing(); return; }
        try
        {
            _session.MediaPropertiesChanged += OnMediaChanged;
            _session.PlaybackInfoChanged += OnPlaybackChanged;
        }
        catch (Exception) { _session = null; ShowNothing(); return; }
        UpdateMedia();
        UpdateProgress();
    }

    private void ShowAppLogo()
    {
        RenderOptions.SetBitmapScalingMode(_appLogo, BitmapScalingMode.HighQuality); // 96 px reduits a 14 : net
        ImageSource? logo = null;
        try { logo = ShellApps.LogoFor(_session?.SourceAppUserModelId); } catch (Exception) { }
        _appLogo.Source = logo;
        _appLogo.Visibility = logo != null ? Visibility.Visible : Visibility.Collapsed;
        try { _appLogo.ToolTip = _session?.SourceAppUserModelId; } catch (Exception) { }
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
            TextParts.SetText(_title, string.IsNullOrWhiteSpace(props.Title) ? "Sans titre" : props.Title);
            TextParts.SetText(_artist, props.Artist ?? "");
            SetButtons(true);
            var img = await Cover(props);
            if (session != _session || version != _mediaVersion) return;
            _cover.Background = img != null
                ? new ImageBrush(img) { Stretch = Stretch.UniformToFill }
                : DefaultCover();
            _cover.Child = img == null ? Icons.Shape("music", 20) : null;
            AccentColor = img is BitmapSource bitmap ? CoverAccent(bitmap) : null;
            _bar.SetAppearance(null, _advancedGraphics);
            AccentChanged?.Invoke();
        }
        catch (Exception) { if (session == _session && version == _mediaVersion) ShowNothing(); }
    }

    private static async Task<ImageSource?> Cover(GlobalSystemMediaTransportControlsSessionMediaProperties props)
    {
        if (props.Thumbnail == null) return null;
        try
        {
            using var ras = await props.Thumbnail.OpenReadAsync();
            using var stream = ras.AsStream();
            var img = new BitmapImage();
            img.BeginInit();
            img.CacheOption = BitmapCacheOption.OnLoad; // copie en memoire : le flux peut etre ferme
            img.DecodePixelWidth = 192;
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
            if (_playing != playing)
            {
                _playing = playing;
                GlassMotion.PlaybackIcon(_play, playing);
                UpdateVisualizer();
            }
            var pos = t.Position - t.StartTime;
            // la position n'est mise a jour que de temps en temps par le lecteur : on extrapole pendant la lecture
            if (playing && t.LastUpdatedTime > DateTimeOffset.MinValue) pos += DateTimeOffset.Now - t.LastUpdatedTime;
            var end = t.EndTime - t.StartTime;
            if (end > TimeSpan.Zero && pos > end) pos = end;
            _bar.SetProgress(MusicFormat.Progress(pos, end), _open && playing);
            if (!_bar.IsDragging) TextParts.SetText(_times, end > TimeSpan.Zero ? $"{MusicFormat.Time(pos)} / {MusicFormat.Time(end)}" : "");
        }
        catch (Exception) { }
    }

    private async void Run(Func<GlobalSystemMediaTransportControlsSession, Task<bool>> action)
    {
        if (_session == null) return;
        try { await action(_session); } catch (Exception) { }
    }

    private void ShowNothing()
    {
        TextParts.SetText(_title, "Rien en lecture");
        TextParts.SetText(_artist, "");
        TextParts.SetText(_times, "");
        _cover.Background = DefaultCover();
        _cover.Child = Icons.Shape("music", 20);
        _playing = false;
        GlassMotion.PlaybackIcon(_play, false);
        UpdateVisualizer();
        _bar.SetProgress(0, false);
        AccentColor = null;
        _bar.SetAppearance(null, _advancedGraphics);
        AccentChanged?.Invoke();
        SetButtons(false);
    }

    private void SetButtons(bool enabled)
    {
        foreach (var b in new[] { _prev, _play, _next }) b.IsEnabled = enabled;
        _play.Opacity = enabled ? 1 : 0.45;
        RevealControls();
    }

    private static Brush DefaultCover() =>
        new LinearGradientBrush(Color.FromArgb(42, 255, 255, 255), Color.FromArgb(10, 255, 255, 255), 45);

    internal static Color CoverAccent(BitmapSource source)
    {
        var thumbnail = new TransformedBitmap(source, new ScaleTransform(12.0 / source.PixelWidth, 12.0 / source.PixelHeight));
        var stride = thumbnail.PixelWidth * 4;
        var pixels = new byte[stride * thumbnail.PixelHeight];
        new FormatConvertedBitmap(thumbnail, PixelFormats.Bgra32, null, 0).CopyPixels(pixels, stride, 0);
        double red = 0, green = 0, blue = 0, total = 0;
        for (int i = 0; i < pixels.Length; i += 4)
        {
            var r = pixels[i + 2];
            var g = pixels[i + 1];
            var b = pixels[i];
            var brightest = Math.Max(r, Math.Max(g, b));
            var saturation = (brightest - Math.Min(r, Math.Min(g, b))) / 255.0;
            var weight = pixels[i + 3] / 255.0 * (0.06 + saturation * saturation) * (0.2 + brightest / 255.0);
            red += r * weight;
            green += g * weight;
            blue += b * weight;
            total += weight;
        }
        if (total == 0) return Colors.White;
        var gain = Math.Max(1, total * 180 / Math.Max(1, Math.Max(red, Math.Max(green, blue))));
        return Color.FromRgb((byte)Math.Min(255, red * gain / total), (byte)Math.Min(255, green * gain / total),
            (byte)Math.Min(255, blue * gain / total));
    }

    public void Dispose()
    {
        Pause();
        _visualizer.Dispose();
    }
}
