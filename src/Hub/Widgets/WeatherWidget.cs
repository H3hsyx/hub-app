using System.Globalization;
using System.Net.Http;
using System.Text.Json;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Threading;
using Hub.Core;

namespace Hub.Widgets;

public sealed record WeatherNow(double TemperatureC, int Code);
public sealed record Place(string Name, double Latitude, double Longitude);
public sealed record HourForecast(DateTime Time, double TemperatureC, int Code, int? RainChance);
public sealed record Forecast(WeatherNow Now, double? MinC, double? MaxC, int? RainChance, IReadOnlyList<HourForecast> Hours);

/// <summary>Open-Meteo : gratuit, sans cle. Seule la ville choisie par l'utilisateur est envoyee.</summary>
public static class WeatherApi
{
    public static Place? ParsePlace(string json)
    {
        try
        {
            using var doc = JsonDocument.Parse(json);
            if (!doc.RootElement.TryGetProperty("results", out var results) || results.ValueKind != JsonValueKind.Array || results.GetArrayLength() == 0)
                return null;
            var r = results[0];
            return new Place(r.GetProperty("name").GetString() ?? "", r.GetProperty("latitude").GetDouble(), r.GetProperty("longitude").GetDouble());
        }
        catch (Exception e) when (e is JsonException or KeyNotFoundException or InvalidOperationException) { return null; }
    }

    public static WeatherNow? ParseNow(string json)
    {
        try
        {
            using var doc = JsonDocument.Parse(json);
            var c = doc.RootElement.GetProperty("current");
            return new WeatherNow(c.GetProperty("temperature_2m").GetDouble(), c.GetProperty("weather_code").GetInt32());
        }
        catch (Exception e) when (e is JsonException or KeyNotFoundException or InvalidOperationException or FormatException) { return null; }
    }

    /// <summary>
    /// Previsions (fuseau du lieu) : maintenant, min/max et risque de pluie du jour, et les prochaines heures
    /// a partir de l'heure en cours. null si la reponse est inutilisable.
    /// </summary>
    public static Forecast? ParseForecast(string json, DateTime nowLocal, int hours = 6)
    {
        try
        {
            using var doc = JsonDocument.Parse(json);
            var r = doc.RootElement;
            var c = r.GetProperty("current");
            var now = new WeatherNow(c.GetProperty("temperature_2m").GetDouble(), c.GetProperty("weather_code").GetInt32());
            double? min = null, max = null;
            int? rain = null;
            if (r.TryGetProperty("daily", out var d))
            {
                min = First(d, "temperature_2m_min");
                max = First(d, "temperature_2m_max");
                rain = First(d, "precipitation_probability_max") is { } p ? (int)Math.Round(p) : null;
            }
            var list = new List<HourForecast>();
            if (r.TryGetProperty("hourly", out var h) && h.TryGetProperty("time", out var times))
            {
                var temps = h.GetProperty("temperature_2m");
                var codes = h.GetProperty("weather_code");
                h.TryGetProperty("precipitation_probability", out var probs);
                var start = new DateTime(nowLocal.Year, nowLocal.Month, nowLocal.Day, nowLocal.Hour, 0, 0);
                for (var i = 0; i < times.GetArrayLength() && list.Count < hours; i++)
                {
                    if (!DateTime.TryParse(times[i].GetString(), CultureInfo.InvariantCulture, DateTimeStyles.None, out var t) || t < start) continue;
                    if (temps[i].ValueKind != JsonValueKind.Number || codes[i].ValueKind != JsonValueKind.Number) continue;
                    int? chance = probs.ValueKind == JsonValueKind.Array && i < probs.GetArrayLength() && probs[i].ValueKind == JsonValueKind.Number ? probs[i].GetInt32() : null;
                    list.Add(new HourForecast(t, temps[i].GetDouble(), codes[i].GetInt32(), chance));
                }
            }
            return new Forecast(now, min, max, rain, list);
        }
        catch (Exception e) when (e is JsonException or KeyNotFoundException or InvalidOperationException or FormatException or IndexOutOfRangeException) { return null; }

        static double? First(JsonElement daily, string name) =>
            daily.TryGetProperty(name, out var a) && a.ValueKind == JsonValueKind.Array && a.GetArrayLength() > 0 && a[0].ValueKind == JsonValueKind.Number ? a[0].GetDouble() : null;
    }

    public static async Task<Forecast?> GetForecastAsync(HttpClient http, Place p) =>
        ParseForecast(await http.GetStringAsync(string.Create(CultureInfo.InvariantCulture,
            $"https://api.open-meteo.com/v1/forecast?latitude={p.Latitude}&longitude={p.Longitude}&current=temperature_2m,weather_code&hourly=temperature_2m,weather_code,precipitation_probability&daily=temperature_2m_max,temperature_2m_min,precipitation_probability_max&timezone=auto&forecast_days=2")),
            DateTime.Now);

    /// <summary>Code meteo WMO -> libelle et symbole.</summary>
    public static (string label, string glyph) Describe(int code) => code switch
    {
        0 => ("Ensoleillé", "☀"),
        1 or 2 => ("Peu nuageux", "⛅"),
        3 => ("Couvert", "☁"),
        45 or 48 => ("Brouillard", "🌫"),
        >= 51 and <= 57 => ("Bruine", "🌦"),
        >= 61 and <= 67 => ("Pluie", "🌧"),
        >= 71 and <= 77 => ("Neige", "❄"),
        >= 80 and <= 82 => ("Averses", "🌦"),
        85 or 86 => ("Averses de neige", "🌨"),
        >= 95 and <= 99 => ("Orage", "⛈"),
        _ => ("—", "·"),
    };

    // « + 0.0 » : Math.Round(-0.3) donne -0, que .NET affiche « -0 »
    public static string FormatTemp(double c) => $"{Math.Round(c, MidpointRounding.AwayFromZero) + 0.0:0}°";

    public static async Task<Place?> FindPlaceAsync(HttpClient http, string city) =>
        ParsePlace(await http.GetStringAsync(
            $"https://geocoding-api.open-meteo.com/v1/search?name={Uri.EscapeDataString(city)}&count=1&language=fr"));

    public static async Task<WeatherNow?> GetNowAsync(HttpClient http, Place p) =>
        ParseNow(await http.GetStringAsync(string.Create(CultureInfo.InvariantCulture,
            $"https://api.open-meteo.com/v1/forecast?latitude={p.Latitude}&longitude={p.Longitude}&current=temperature_2m,weather_code")));
}

public sealed class WeatherWidget : IWidget, IWidgetChanged, IWidgetAdaptive
{
    private static readonly HttpClient Http = new() { Timeout = TimeSpan.FromSeconds(10) };
    private static readonly TimeSpan MaxAge = TimeSpan.FromMinutes(30);

    private readonly WidgetInstance _instance;
    private readonly TextBlock _glyph, _temp, _label, _place;
    private DockPanel _body = null!;
    private FrameworkElement _header = null!;
    private readonly DispatcherTimer _refresh = new() { Interval = MaxAge };
    private WeatherNow? _last;
    private DateTime _lastAt = DateTime.MinValue;
    private bool _loading, _reloadPending;

    public WeatherWidget(WidgetInstance instance)
    {
        _instance = instance;
        _refresh.Tick += async (_, _) => await LoadAsync();
        Parts = new TextParts(instance);
        var title = Parts.DefineHeader("Météo", "sun", Color.FromRgb(0x2F, 0x8F, 0xE8));
        Parts.Define("glyph", "Symbole", new TextDefaults(50, FontWeights.Normal));
        Parts.Define("temp", "Température", new TextDefaults(52, FontWeights.Light));
        Parts.Define("desc", "Description", new TextDefaults(14, FontWeights.SemiBold, 0.9));
        Parts.Define("city", "Ville", new TextDefaults(12, FontWeights.Normal, 0.65));
        _glyph = Parts.Create("glyph");
        _temp = Parts.Create("temp");
        _label = Parts.Create("desc");
        _place = Parts.Create("city");
        _label.TextWrapping = TextWrapping.Wrap;
        // grande temperature a gauche, symbole a droite, centres dans la carte (avant : colles en haut a gauche)
        var left = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        _temp.Margin = new Thickness(-2, -8, 0, 0); // la police fine a beaucoup d'espace au-dessus des chiffres
        left.Children.Add(_temp);
        left.Children.Add(_label);
        left.Children.Add(_place);
        _glyph.VerticalAlignment = VerticalAlignment.Center;
        _glyph.Margin = new Thickness(12, 0, 4, 0);
        var body = _body = new DockPanel { VerticalAlignment = VerticalAlignment.Center };
        DockPanel.SetDock(_glyph, Dock.Right);
        body.Children.Add(_glyph);
        body.Children.Add(left);
        var root = new DockPanel();
        DockPanel.SetDock(title, Dock.Top);
        root.Children.Add(title);
        root.Children.Add(body);
        _header = title;
        View = root;
        Show();
    }

    public event Action? Changed;

    public void SetShape(WidgetShape shape)
    {
        var compact = shape.Size == WidgetSizeClass.Compact;
        _label.Visibility = compact && !shape.Horizontal ? Visibility.Collapsed : Visibility.Visible;
        _place.Visibility = compact ? Visibility.Collapsed : Visibility.Visible;
        _header.Visibility = compact && !shape.Horizontal ? Visibility.Collapsed : Visibility.Visible; // tout petit : l'en-tete laisse la place a la temperature
        DockPanel.SetDock(_glyph, shape.Vertical ? Dock.Top : Dock.Right);
        _glyph.HorizontalAlignment = shape.Vertical ? HorizontalAlignment.Left : HorizontalAlignment.Stretch;
        _glyph.Margin = shape.Vertical ? new Thickness(0, 0, 0, 6) : new Thickness(12, 0, 4, 0);
        WidgetUi.Recompose(View);
    }
    public FrameworkElement View { get; }
    public TextParts Parts { get; }
    private string City => (_instance.Options.GetValueOrDefault("city") ?? "").Trim();

    public async void Resume()
    {
        _refresh.Start();
        if (DateTime.Now - _lastAt > MaxAge) await LoadAsync();
    }

    public void Pause() => _refresh.Stop();

    public async void ApplyOptions()
    {
        _last = null;
        _lastAt = DateTime.MinValue;
        await LoadAsync();
    }

    public FrameworkElement? CreateSettingsView()
    {
        var panel = new StackPanel();
        panel.Children.Add(new TextBlock { Text = "Ville", Foreground = Brushes.Gainsboro });
        var box = new TextBox { Text = City, Width = 220, HorizontalAlignment = HorizontalAlignment.Left };
        box.TextChanged += (_, _) =>
        {
            _instance.Options["city"] = box.Text.Trim();
            // nouvelle ville : le lieu en cache n'est plus valable
            _instance.Options.Remove("lat");
            _instance.Options.Remove("lon");
            _instance.Options.Remove("place");
        };
        panel.Children.Add(box);
        return panel;
    }

    private async Task LoadAsync()
    {
        // un chargement est deja en cours (ex. la ville vient de changer) : on relancera a la fin
        if (_loading) { _reloadPending = true; return; }
        var city = City;
        if (city.Length == 0) { Show(message: "Choisis une ville dans les réglages"); return; }
        _loading = true;
        try
        {
            var place = CachedPlace();
            if (place == null)
            {
                place = await WeatherApi.FindPlaceAsync(Http, city);
                if (city != City) return; // ville changee pendant l'attente : resultat perime, on n'ecrit rien
                if (place == null) { Show(message: "Ville introuvable"); return; }
                _instance.Options["lat"] = place.Latitude.ToString(CultureInfo.InvariantCulture);
                _instance.Options["lon"] = place.Longitude.ToString(CultureInfo.InvariantCulture);
                _instance.Options["place"] = place.Name;
                Changed?.Invoke(); // le lieu trouve est sauvegarde : pas de nouveau geocodage au prochain lancement
            }
            var now = await WeatherApi.GetNowAsync(Http, place);
            if (city != City) return;
            if (now == null) { Show(message: "Météo indisponible"); return; }
            _last = now;
            _lastAt = DateTime.Now;
            Show();
        }
        catch (Exception) // reseau coupe, delai depasse, serveur en erreur…
        {
            if (city == City) Show(message: "Météo indisponible");
        }
        finally
        {
            _loading = false;
            // dans le finally : les « return » du try (resultat perime) ne doivent pas empecher la relance
            if (_reloadPending)
            {
                _reloadPending = false;
                await LoadAsync();
            }
        }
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
        if (_last is { } w)
        {
            var (label, glyph) = WeatherApi.Describe(w.Code);
            TextParts.SetText(_glyph, glyph);
            TextParts.SetText(_temp, WeatherApi.FormatTemp(w.TemperatureC));
            TextParts.SetText(_label, message ?? label); // en cas d'erreur, on garde la derniere valeur connue
        }
        else
        {
            TextParts.SetText(_glyph, "");
            TextParts.SetText(_temp, "");
            TextParts.SetText(_label, message ?? (City.Length == 0 ? "Choisis une ville dans les réglages" : "Chargement…"));
        }
        TextParts.SetText(_place, _instance.Options.GetValueOrDefault("place") ?? City);
    }
}
