using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Documents;
using System.Windows.Media;
using System.Windows.Threading;
using Hub.Core;

namespace Hub.Widgets;

public sealed class ClockWidget : IWidget, IWidgetAdaptive
{

    private static readonly CultureInfo Fr = CultureInfo.GetCultureInfo("fr-FR");
    private readonly WidgetInstance _instance;
    private readonly TextBlock _time, _date;
    private readonly StackPanel _stack = new();
    private readonly DispatcherTimer _timer = new() { Interval = TimeSpan.FromSeconds(1) };

    public ClockWidget(WidgetInstance instance)
    {
        _instance = instance;
        Parts = new TextParts(instance, relative: true);
        Parts.Define("time", "Heure", new TextDefaults(64, FontWeights.Light));
        Parts.Define("date", "Date", new TextDefaults(18, FontWeights.Normal, 0.8));
        _time = Parts.Create("time");
        _date = Parts.Create("date");
        _time.HorizontalAlignment = _date.HorizontalAlignment = HorizontalAlignment.Center;
        _stack.Children.Add(_time);
        _stack.Children.Add(_date);
        // Viewbox : le texte suit la taille du widget quand on le redimensionne
        View = new Viewbox { Child = _stack, Margin = new Thickness(8) };
        _timer.Tick += (_, _) => Refresh();
        Refresh();
    }

    public FrameworkElement View { get; }

    public void SetShape(WidgetShape shape)
    {
        _date.Visibility = shape.Size == WidgetSizeClass.Compact && !shape.Horizontal ? Visibility.Collapsed : Visibility.Visible;
        var side = shape.Banner; // vrai bandeau : date a droite de l'heure
        _stack.Orientation = side ? Orientation.Horizontal : Orientation.Vertical;
        _date.VerticalAlignment = VerticalAlignment.Center;
        _date.Margin = side ? new Thickness(18, 0, 0, 0) : new Thickness(0);
        WidgetUi.Recompose(View);
    }
    public TextParts Parts { get; }

    private bool TwelveHour => _instance.Options.GetValueOrDefault("format") == "12h";
    private bool Seconds => _instance.Options.GetValueOrDefault("seconds") == "true";

    public void Resume() { Refresh(); _timer.Start(); }
    public void Pause() => _timer.Stop();
    public void ApplyOptions() => Refresh();

    private void Refresh()
    {
        var now = DateTime.Now;
        var fmt = (TwelveHour ? "h:mm" : "HH:mm") + (Seconds ? ":ss" : "") + (TwelveHour ? " tt" : "");
        TextParts.SetText(_time, now.ToString(fmt, TwelveHour ? CultureInfo.InvariantCulture : Fr));
        TextParts.SetText(_date, now.ToString("dddd d MMMM", Fr));
    }

    public FrameworkElement? CreateSettingsView()
    {
        var panel = new StackPanel();
        var twelve = new CheckBox { Content = "Format 12 heures (AM/PM)", IsChecked = TwelveHour, Margin = new Thickness(0, 4, 0, 4) };
        twelve.Click += (_, _) => _instance.Options["format"] = twelve.IsChecked == true ? "12h" : "24h";
        var secs = new CheckBox { Content = "Afficher les secondes", IsChecked = Seconds, Margin = new Thickness(0, 4, 0, 4) };
        secs.Click += (_, _) => _instance.Options["seconds"] = secs.IsChecked == true ? "true" : "false";
        panel.Children.Add(twelve);
        panel.Children.Add(secs);
        return panel;
    }
}
