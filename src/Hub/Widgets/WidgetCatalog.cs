using Hub.Core;

namespace Hub.Widgets;

/// <summary>
/// Tous les types de widgets, dans l'ordre du selecteur « ＋ ».
/// Les fabriques sont des lambdas : la classe d'un widget (et ses dependances) n'est chargee qu'a la premiere pose.
/// Ne jamais referencer une classe de widget ailleurs qu'ici.
/// </summary>
public static class WidgetCatalog
{
    public static IReadOnlyList<WidgetType> All { get; } = new[]
    {
        new WidgetType("clock", "Horloge", 0.2, 0.14, i => new ClockWidget(i), "clock"),
        new WidgetType("clockweather", "Horloge et météo", 0.28, 0.26, i => new ClockWeatherWidget(i), "sun"),
        new WidgetType("music", "Musique", 0.25, 0.18, i => new MusicWidget(i), "music"),
        new WidgetType("spotify", "Spotify", 0.26, 0.62, i => new SpotifyWidget(i), "music"),
        new WidgetType("spotify-lyrics", "Paroles (Spotify)", 0.26, 0.42, i => { i.Options.TryAdd("mode", "lyrics"); return new SpotifyWidget(i); }, "note"),
        new WidgetType("youtube", "YouTube", 0.24, 0.4, i => new YouTubeWidget(i), "video"),
        new WidgetType("twitch", "Twitch", 0.24, 0.36, i => new TwitchWidget(i), "live"),
        new WidgetType("launcher", "Lanceur (applis et sites)", 0.26, 0.34, i => new LauncherWidget(i), "apps"),
        new WidgetType("apps", "Applications", 0.22, 0.2, i => new AppsWidget(i), "apps"),
        new WidgetType("sites", "Sites favoris", 0.22, 0.2, i => new SitesWidget(i), "globe"),
        new WidgetType("notifications", "Notifications", 0.22, 0.28, i => new NotificationsWidget(i), "bell"),
        new WidgetType("pc", "Mon PC", 0.18, 0.24, i => new PcWidget(i), "pc"),
        new WidgetType("system", "Volume et système", 0.2, 0.24, i => new SystemWidget(i), "volume"),
        new WidgetType("weather", "Météo", 0.14, 0.16, i => new WeatherWidget(i), "sun"),
        new WidgetType("timer", "Minuteur", 0.16, 0.18, i => new TimerWidget(i), "timer"),
        new WidgetType("calendar", "Calendrier", 0.2, 0.3, i => new CalendarWidget(i), "calendar"),
        new WidgetType("notes", "Notes rapides", 0.2, 0.25, i => new NotesWidget(i), "note"),
    };
}
