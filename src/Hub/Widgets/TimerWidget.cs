using System.Globalization;
using System.Media;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Threading;
using Hub.Core;

namespace Hub.Widgets;

public sealed class TimerState
{
    public TimeSpan Duration { get; set; } = TimeSpan.FromMinutes(5);
    public DateTime? EndsAt { get; private set; }

    /// <summary>Temps restant gele par une pause ; null si pas en pause.</summary>
    public TimeSpan? PausedLeft { get; private set; }

    /// <summary>Demarre, ou reprend apres une pause avec le temps qui restait.</summary>
    public void Start(DateTime now)
    {
        EndsAt = now + (PausedLeft ?? Duration);
        PausedLeft = null;
    }

    public void Pause(DateTime now)
    {
        if (EndsAt == null) return;
        PausedLeft = Remaining(now);
        EndsAt = null;
    }

    /// <summary>Arret complet : la prochaine fois repart de la duree entiere.</summary>
    public void Stop()
    {
        EndsAt = null;
        PausedLeft = null;
    }

    public void AddMinute(DateTime now)
    {
        if (EndsAt is { } end) EndsAt = end.AddMinutes(1);
        else if (PausedLeft is { } left) PausedLeft = left + TimeSpan.FromMinutes(1);
        else Duration += TimeSpan.FromMinutes(1);
    }

    public TimeSpan Remaining(DateTime now) =>
        EndsAt is { } end ? (end > now ? end - now : TimeSpan.Zero) : PausedLeft ?? Duration;

    public bool IsDone(DateTime now) => EndsAt is { } end && end <= now;

    /// <summary>Part du temps restant sur la duree reglee (0-1), pour la barre de progression.</summary>
    public double Fraction(DateTime now) =>
        Duration <= TimeSpan.Zero ? 0 : Math.Clamp(Remaining(now).TotalSeconds / Duration.TotalSeconds, 0, 1);

    public static string Format(TimeSpan t)
    {
        // arrondi a la seconde superieure : « 00:01 » jusqu'au bout, jamais « 00:00 » avant la fin
        var s = (long)Math.Ceiling(t.TotalSeconds);
        return s >= 3600 ? $"{s / 3600}:{s / 60 % 60:00}:{s % 60:00}" : $"{s / 60:00}:{s % 60:00}";
    }

    public static TimeSpan ParseMinutes(string? s) =>
        int.TryParse(s, NumberStyles.Integer, CultureInfo.InvariantCulture, out var m) && m > 0
            ? TimeSpan.FromMinutes(Math.Min(m, 24 * 60))
            : TimeSpan.FromMinutes(5);
}

public sealed class TimerWidget : IWidget, IDisposable
{
    private readonly WidgetInstance _instance;
    private readonly TimerState _state = new();
    private readonly TextBlock _time;
    private readonly Hub.Windows.GlassProgressBar _bar = new() { Height = 10, Margin = new Thickness(8, 2, 8, 10) };
    private readonly Button _playPause;
    private readonly DispatcherTimer _refresh = new() { Interval = TimeSpan.FromSeconds(1) };
    // seule minuterie qui continue hub ferme : programmee pour l'heure de fin, aucun travail avant
    private readonly DispatcherTimer _end = new();

    public TimerWidget(WidgetInstance instance)
    {
        _instance = instance;
        Parts = new TextParts(instance, relative: true);
        var title = Parts.DefineHeader("Minuteur", "timer", Color.FromRgb(0xE8, 0x4A, 0x3C));
        Parts.Define("time", "Temps", new TextDefaults(48, FontWeights.Light));
        _time = Parts.Create("time");
        _time.HorizontalAlignment = HorizontalAlignment.Center;
        _state.Duration = TimerState.ParseMinutes(instance.Options.GetValueOrDefault("minutes"));
        _refresh.Tick += (_, _) => Refresh();
        _end.Tick += (_, _) => Finished();

        _playPause = WidgetUi.IconButton("play", "Démarrer / pause", PlayPause);
        var buttons = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center };
        buttons.Children.Add(_playPause);
        buttons.Children.Add(WidgetUi.IconButton("reset", "Remettre à zéro", Reset));
        buttons.Children.Add(WidgetUi.IconButton("+1", "Ajouter une minute", () => { _state.AddMinute(DateTime.Now); Schedule(); Refresh(); }));

        _bar.SetAppearance(Color.FromRgb(0xF0, 0x5A, 0x4A), advanced: true);
        var stack = new StackPanel();
        stack.Children.Add(title);
        stack.Children.Add(new Viewbox { Child = _time, MaxHeight = 80 });
        stack.Children.Add(_bar); // temps restant, comme la barre du lecteur Musique
        stack.Children.Add(buttons);
        View = stack;
        Refresh();
    }

    public FrameworkElement View { get; }
    public TextParts Parts { get; }

    public void Resume() { Refresh(); _refresh.Start(); }
    public void Pause() => _refresh.Stop();   // _end continue : le minuteur sonne meme hub ferme
    public void Dispose() { _refresh.Stop(); _end.Stop(); }

    public void ApplyOptions()
    {
        _state.Duration = TimerState.ParseMinutes(_instance.Options.GetValueOrDefault("minutes"));
        Refresh();
    }

    public FrameworkElement? CreateSettingsView()
    {
        var panel = new StackPanel();
        panel.Children.Add(new TextBlock { Text = "Durée en minutes", Foreground = Brushes.Gainsboro });
        var box = new TextBox { Text = ((int)_state.Duration.TotalMinutes).ToString(CultureInfo.InvariantCulture), Width = 80, HorizontalAlignment = HorizontalAlignment.Left };
        box.TextChanged += (_, _) => _instance.Options["minutes"] = box.Text.Trim();
        panel.Children.Add(box);
        return panel;
    }

    private void PlayPause()
    {
        if (_state.EndsAt == null) _state.Start(DateTime.Now); else _state.Pause(DateTime.Now);
        Schedule();
        Refresh();
    }

    private void Reset()
    {
        _state.Stop();
        _state.Duration = TimerState.ParseMinutes(_instance.Options.GetValueOrDefault("minutes"));
        Schedule();
        Refresh();
    }

    private void Schedule()
    {
        _end.Stop();
        if (_state.EndsAt is not { } end) return;
        var wait = end - DateTime.Now;
        _end.Interval = wait > TimeSpan.Zero ? wait : TimeSpan.FromMilliseconds(1);
        _end.Start();
    }

    private void Finished()
    {
        _end.Stop();
        _state.Stop();
        _state.Duration = TimerState.ParseMinutes(_instance.Options.GetValueOrDefault("minutes"));
        Refresh();
        var shown = Hub.Interop.Toasts.Show("Minuteur terminé", $"Ton minuteur de {(int)_state.Duration.TotalMinutes} min est fini.");
        var hubOpen = Window.GetWindow(View) is Hub.Windows.HubWindow { IsOpen: true };
        var (sound, popup) = TimerAlert.Extra(shown, Hub.Interop.Native.NotificationState(), hubOpen);
        if (sound) SystemSounds.Exclamation.Play();
        if (popup) new TimerDonePopup().Show();
    }

    private void Refresh()
    {
        TextParts.SetText(_time, TimerState.Format(_state.Remaining(DateTime.Now)));
        _bar.SetProgress(_state.Fraction(DateTime.Now), animate: _state.EndsAt != null);
        WidgetUi.SetIcon(_playPause, _state.EndsAt == null ? "play" : "pause");
    }
}

public static class TimerAlert
{
    private const int QUNS_ACCEPTS_NOTIFICATIONS = 5;

    /// <summary>
    /// Faut-il ajouter un son et la petite fenetre a la notification Windows ?
    /// Oui si elle n'a pas pu partir, si Windows ne l'affichera pas (ne pas deranger, plein ecran, jeu),
    /// ou si le hub (plein ecran) est ouvert : sinon le minuteur finirait en silence.
    /// </summary>
    public static (bool sound, bool popup) Extra(bool toastShown, int notificationState, bool hubOpen)
    {
        var silent = !toastShown || notificationState != QUNS_ACCEPTS_NOTIFICATIONS || hubOpen;
        return (silent, silent);
    }
}

/// <summary>
/// Petite fenetre « Minuteur termine » en bas a droite, toujours au-dessus, fermee seule apres 30 s.
/// Choix : une app non installee ne peut pas envoyer de notification Windows fiable (plan 4 : installeur).
/// </summary>
public sealed class TimerDonePopup : Window
{
    public TimerDonePopup()
    {
        WindowStyle = WindowStyle.None;
        ResizeMode = ResizeMode.NoResize;
        Topmost = true;
        ShowInTaskbar = false;
        ShowActivated = false; // ne vole pas le clavier (jeu, frappe en cours)
        SizeToContent = SizeToContent.WidthAndHeight;
        Background = new SolidColorBrush(Color.FromRgb(0x20, 0x20, 0x26));

        var ok = new Button { Content = "OK", Width = 70, Margin = new Thickness(16, 0, 0, 0) };
        ok.Click += (_, _) => Close();
        var row = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(18, 14, 18, 14) };
        row.Children.Add(new TextBlock { Text = "⏰  Minuteur terminé", Foreground = Brushes.White, FontSize = 16, VerticalAlignment = VerticalAlignment.Center });
        row.Children.Add(ok);
        Content = new Border { BorderBrush = new SolidColorBrush(WidgetUi.Accent), BorderThickness = new Thickness(1), Child = row };

        Loaded += (_, _) =>
        {
            var work = SystemParameters.WorkArea;
            Left = work.Right - ActualWidth - 16;
            Top = work.Bottom - ActualHeight - 16;
        };
        var autoClose = new DispatcherTimer { Interval = TimeSpan.FromSeconds(30) };
        autoClose.Tick += (_, _) => { autoClose.Stop(); Close(); };
        autoClose.Start();
    }
}
