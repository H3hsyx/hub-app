using System.Globalization;
using System.Net.Http;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Shapes;
using System.Windows.Threading;
using Hub.Core;
using Hub.Windows;

namespace Hub.Widgets;

/// <summary>
/// Fond meteo tres discret derriere le widget : quelques gouttes, flocons, un halo de soleil ou des nuages lents.
/// Tourne seulement hub ouvert et si les animations sont permises ; jamais de flash.
/// </summary>
internal sealed class WeatherAmbience : Canvas
{
    private string _kind = "";
    private bool _running;
    private static readonly Random Rng = new(7);

    public WeatherAmbience()
    {
        IsHitTestVisible = false;
        ClipToBounds = true;
        SizeChanged += (_, _) => Rebuild();
    }

    /// <summary>Code meteo WMO -> famille d'animation ; la nuit, pas de soleil.</summary>
    public static string KindOf(int code, bool night) => code switch
    {
        0 => night ? "" : "sun",
        1 or 2 or 3 => "clouds",
        45 or 48 => "fog",
        >= 51 and <= 67 or >= 80 and <= 82 or >= 95 => "rain",
        >= 71 and <= 77 or 85 or 86 => "snow",
        _ => "",
    };

    public void Set(string kind, bool running)
    {
        running &= GlassTheme.Animations;
        if (kind == _kind && running == _running) return;
        _kind = kind;
        _running = running;
        Rebuild();
    }

    private void Rebuild()
    {
        foreach (UIElement c in Children) c.BeginAnimation(LeftProperty, null);
        Children.Clear();
        if (!_running || _kind.Length == 0 || ActualWidth < 20 || ActualHeight < 20) return;
        double w = ActualWidth, h = ActualHeight;
        switch (_kind)
        {
            case "rain":
                for (var i = 0; i < 16; i++)
                    Fall(new Rectangle { Width = 1.2, Height = 12, Fill = new SolidColorBrush(Color.FromArgb(0x40, 0xBF, 0xD8, 0xFF)) }, Rng.NextDouble() * w, h, 1.1 + Rng.NextDouble() * 0.8, 0);
                break;
            case "snow":
                for (var i = 0; i < 18; i++)
                {
                    var size = 2 + Rng.NextDouble() * 2.5;
                    Fall(new Ellipse { Width = size, Height = size, Fill = new SolidColorBrush(Color.FromArgb(0x55, 0xFF, 0xFF, 0xFF)) }, Rng.NextDouble() * w, h, 6 + Rng.NextDouble() * 4, 14);
                }
                break;
            case "sun":
                var glow = new Ellipse
                {
                    Width = h * 1.4, Height = h * 1.4,
                    Fill = new RadialGradientBrush(Color.FromArgb(0x40, 0xFF, 0xD2, 0x7A), Color.FromArgb(0, 0xFF, 0xD2, 0x7A)),
                };
                SetLeft(glow, w - h * 0.9); SetTop(glow, -h * 0.6);
                Children.Add(glow);
                glow.BeginAnimation(OpacityProperty, new DoubleAnimation(0.55, 1, TimeSpan.FromSeconds(6)) { AutoReverse = true, RepeatBehavior = RepeatBehavior.Forever, EasingFunction = new SineEase() });
                break;
            case "clouds":
            case "fog":
                for (var i = 0; i < (_kind == "fog" ? 3 : 2); i++)
                {
                    var cloud = new Ellipse
                    {
                        Width = w * 0.7, Height = _kind == "fog" ? h * 0.35 : h * 0.55,
                        Fill = new RadialGradientBrush(Color.FromArgb(0x24, 0xFF, 0xFF, 0xFF), Color.FromArgb(0, 0xFF, 0xFF, 0xFF)),
                    };
                    SetTop(cloud, _kind == "fog" ? h * (0.25 + 0.25 * i) : h * (0.05 + 0.3 * i));
                    Children.Add(cloud);
                    cloud.BeginAnimation(LeftProperty, new DoubleAnimation(-w * 0.7, w, TimeSpan.FromSeconds(38 + 14 * i))
                        { RepeatBehavior = RepeatBehavior.Forever, BeginTime = TimeSpan.FromSeconds(-12 * i - 5) });
                }
                break;
        }
    }

    private void Fall(FrameworkElement e, double x, double h, double seconds, double drift)
    {
        SetLeft(e, x);
        Children.Add(e);
        var begin = TimeSpan.FromSeconds(-Rng.NextDouble() * seconds); // deja en route : pas de vague synchronisee au depart
        e.BeginAnimation(TopProperty, new DoubleAnimation(-14, h + 4, TimeSpan.FromSeconds(seconds)) { RepeatBehavior = RepeatBehavior.Forever, BeginTime = begin });
        if (drift > 0)
            e.BeginAnimation(LeftProperty, new DoubleAnimation(x - drift, x + drift, TimeSpan.FromSeconds(seconds / 2)) { AutoReverse = true, RepeatBehavior = RepeatBehavior.Forever, BeginTime = begin, EasingFunction = new SineEase() });
    }
}

/// <summary>
/// Horloge et meteo reunies : l'heure et la temperature en grand, la date, le temps qu'il fait, le lieu,
/// min/max et risque de pluie, puis les prochaines heures. Memes reglages que les widgets Horloge et Meteo.
/// </summary>
public sealed class ClockWeatherWidget : IWidget, IWidgetChanged, IWidgetAdaptive
{
    private static readonly HttpClient Http = new() { Timeout = TimeSpan.FromSeconds(10) };
    private static readonly TimeSpan MaxAge = TimeSpan.FromMinutes(30);
    private static readonly CultureInfo Fr = CultureInfo.GetCultureInfo("fr-FR");

    private readonly WidgetInstance _instance;
    private readonly TextBlock _time, _date, _temp, _glyph, _desc, _place;
    private readonly UniformGrid _hours = new() { Rows = 1, Margin = new Thickness(0, 14, 0, 0), VerticalAlignment = VerticalAlignment.Center };
    private readonly DockPanel _top = new();
    private readonly WeatherAmbience _ambience = new();
    private readonly DispatcherTimer _clock = new() { Interval = TimeSpan.FromSeconds(1) };
    private readonly DispatcherTimer _refresh = new() { Interval = MaxAge };
    private Forecast? _forecast;
    private DateTime _loadedAt = DateTime.MinValue;
    private bool _open, _loading, _compact;

    public ClockWeatherWidget(WidgetInstance instance)
    {
        _instance = instance;
        Parts = new TextParts(instance);
        Parts.Define("time", "Heure", new TextDefaults(56, FontWeights.Light));
        Parts.Define("date", "Date", new TextDefaults(14, FontWeights.Normal, 0.75));
        Parts.Define("temp", "Température", new TextDefaults(44, FontWeights.Light));
        Parts.Define("desc", "Temps et lieu", new TextDefaults(GlassTheme.SecondarySize, FontWeights.Normal, 0.75));
        Parts.Define("hours", "Prochaines heures", new TextDefaults(GlassTheme.SecondarySize, FontWeights.SemiBold));
        _time = Parts.Create("time");
        _date = Parts.Create("date");
        _temp = Parts.Create("temp");
        _glyph = new TextBlock { FontSize = 34, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 8, 0) };
        _desc = Parts.Create("desc");
        _place = Parts.Create("desc");
        _time.Margin = new Thickness(-2, -10, 0, 0); // la police fine a beaucoup d'espace au-dessus des chiffres
        _temp.Margin = new Thickness(0, -8, 0, 0);
        foreach (var t in new[] { _desc, _place }) { t.HorizontalAlignment = HorizontalAlignment.Right; t.TextTrimming = TextTrimming.CharacterEllipsis; }

        var left = new StackPanel { VerticalAlignment = VerticalAlignment.Top };
        left.Children.Add(_time);
        left.Children.Add(_date);
        var tempRow = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right };
        tempRow.Children.Add(_glyph);
        tempRow.Children.Add(_temp);
        var right = new StackPanel { VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(12, 0, 0, 0) };
        right.Children.Add(tempRow);
        right.Children.Add(_desc);
        right.Children.Add(_place);
        var top = _top;
        DockPanel.SetDock(right, Dock.Right);
        top.Children.Add(right);
        top.Children.Add(left);
        var content = new DockPanel();
        DockPanel.SetDock(top, Dock.Top);
        content.Children.Add(top);
        content.Children.Add(_hours);
        var root = new Grid();
        root.Children.Add(_ambience);
        root.Children.Add(content);
        View = root;

        _clock.Tick += (_, _) => Tick();
        _refresh.Tick += async (_, _) => await LoadAsync();
        Tick();
        Show();
    }

    public event Action? Changed;
    public FrameworkElement View { get; }
    public TextParts Parts { get; }

    private bool TwelveHour => _instance.Options.GetValueOrDefault("format") == "12h";
    private bool Seconds => _instance.Options.GetValueOrDefault("seconds") == "true";
    private string City => (_instance.Options.GetValueOrDefault("city") ?? "").Trim();

    public async void Resume()
    {
        _open = true;
        Tick();
        _clock.Start();
        _refresh.Start();
        UpdateAmbience();
        if (DateTime.Now - _loadedAt > MaxAge) await LoadAsync();
    }

    public void Pause()
    {
        _open = false;
        _clock.Stop();
        _refresh.Stop();
        _ambience.Set("", false); // plus aucune animation hub ferme
    }

    public async void ApplyOptions()
    {
        Tick();
        _forecast = null;
        _loadedAt = DateTime.MinValue;
        Show();
        await LoadAsync();
    }

    public void SetShape(WidgetShape shape)
    {
        _compact = shape.Size == WidgetSizeClass.Compact;
        // petite carte : l'heure et la temperature restent entieres, en un peu plus petit
        _top.LayoutTransform = _compact ? new ScaleTransform(0.68, 0.68) : Transform.Identity;
        Show();
        WidgetUi.Recompose(View);
    }

    private void Tick()
    {
        var now = DateTime.Now;
        var fmt = (TwelveHour ? "h:mm" : "HH:mm") + (Seconds ? ":ss" : "") + (TwelveHour ? " tt" : "");
        TextParts.SetText(_time, now.ToString(fmt, TwelveHour ? CultureInfo.InvariantCulture : Fr));
        TextParts.SetText(_date, now.ToString("dddd d MMMM", Fr));
    }

    private async Task LoadAsync()
    {
        if (_loading) return;
        var city = City;
        if (city.Length == 0) { Show(); return; }
        _loading = true;
        try
        {
            var place = CachedPlace();
            if (place == null)
            {
                place = await WeatherApi.FindPlaceAsync(Http, city);
                if (city != City || place == null) { Show(place == null ? "Ville introuvable" : null); return; }
                _instance.Options["lat"] = place.Latitude.ToString(CultureInfo.InvariantCulture);
                _instance.Options["lon"] = place.Longitude.ToString(CultureInfo.InvariantCulture);
                _instance.Options["place"] = place.Name;
                Changed?.Invoke(); // lieu trouve une fois : plus de geocodage au prochain lancement
            }
            var forecast = await WeatherApi.GetForecastAsync(Http, place);
            if (city != City) return;
            if (forecast == null) { Show("Météo indisponible"); return; }
            _forecast = forecast;
            _loadedAt = DateTime.Now;
            Show();
        }
        catch (Exception) { if (city == City) Show("Météo indisponible"); } // reseau coupe : on garde la derniere meteo connue
        finally { _loading = false; }
    }

    private Place? CachedPlace()
    {
        var o = _instance.Options;
        return double.TryParse(o.GetValueOrDefault("lat"), NumberStyles.Float, CultureInfo.InvariantCulture, out var lat) &&
               double.TryParse(o.GetValueOrDefault("lon"), NumberStyles.Float, CultureInfo.InvariantCulture, out var lon)
            ? new Place(o.GetValueOrDefault("place") ?? City, lat, lon)
            : null;
    }

    private void Show(string? message = null)
    {
        Parts.Forget("hours");
        _hours.Children.Clear();
        _date.Visibility = _compact ? Visibility.Collapsed : Visibility.Visible;
        _place.Visibility = _desc.Visibility = _compact ? Visibility.Collapsed : Visibility.Visible;
        if (_forecast is not { } f)
        {
            TextParts.SetText(_temp, "");
            _glyph.Text = "";
            TextParts.SetText(_desc, message ?? (City.Length == 0 ? "Choisis une ville dans les réglages" : "Chargement…"));
            TextParts.SetText(_place, "");
            _desc.Visibility = Visibility.Visible;
            UpdateAmbience();
            return;
        }
        var (label, glyph) = WeatherApi.Describe(f.Now.Code);
        TextParts.SetText(_temp, WeatherApi.FormatTemp(f.Now.TemperatureC));
        _glyph.Text = glyph;
        var range = f.MinC is { } min && f.MaxC is { } max ? $" · {WeatherApi.FormatTemp(min)} / {WeatherApi.FormatTemp(max)}" : "";
        TextParts.SetText(_desc, (message ?? label) + range);
        var rain = f.RainChance is >= 10 ? $" · pluie {f.RainChance} %" : "";
        TextParts.SetText(_place, (_instance.Options.GetValueOrDefault("place") ?? City) + rain);
        _hours.Visibility = _compact || f.Hours.Count == 0 ? Visibility.Collapsed : Visibility.Visible;
        foreach (var h in f.Hours) _hours.Children.Add(HourCell(h));
        UpdateAmbience();
    }

    private FrameworkElement HourCell(HourForecast h)
    {
        var cell = new StackPanel { HorizontalAlignment = HorizontalAlignment.Center };
        cell.Children.Add(new TextBlock { Text = h.Time.Hour == DateTime.Now.Hour ? "Maint." : $"{h.Time.Hour} h", FontSize = GlassTheme.MetaSize, Opacity = 0.6, HorizontalAlignment = HorizontalAlignment.Center });
        cell.Children.Add(new TextBlock { Text = WeatherApi.Describe(h.Code).glyph, FontSize = 20, HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(0, 3, 0, 3) });
        var temp = Parts.Create("hours", WeatherApi.FormatTemp(h.TemperatureC));
        temp.HorizontalAlignment = HorizontalAlignment.Center;
        cell.Children.Add(temp);
        if (h.RainChance is >= 20) // risque reel annonce par Open-Meteo, seulement s'il compte
            cell.Children.Add(new TextBlock { Text = $"{h.RainChance} %", FontSize = 10, Foreground = new SolidColorBrush(Color.FromRgb(0x8C, 0xC4, 0xFF)), HorizontalAlignment = HorizontalAlignment.Center });
        return cell;
    }

    private void UpdateAmbience()
    {
        var hour = DateTime.Now.Hour;
        var kind = _forecast is { } f ? WeatherAmbience.KindOf(f.Now.Code, hour < 7 || hour >= 19) : "";
        _ambience.Set(kind, _open);
    }

    public FrameworkElement? CreateSettingsView()
    {
        // memes reglages que les widgets Meteo et Horloge (ils ecrivent dans les options de ce widget)
        var panel = new StackPanel();
        if (new WeatherWidget(_instance).CreateSettingsView() is { } weather) panel.Children.Add(weather);
        if (new ClockWidget(_instance).CreateSettingsView() is FrameworkElement clock) { clock.Margin = new Thickness(0, 12, 0, 0); panel.Children.Add(clock); }
        return panel;
    }
}
