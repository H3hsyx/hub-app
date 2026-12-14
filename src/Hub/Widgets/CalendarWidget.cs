using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;
using Hub.Core;

namespace Hub.Widgets;

public static class CalendarMath
{
    /// <summary>42 jours (6 semaines) affiches pour ce mois, semaine commencant le lundi.</summary>
    public static IReadOnlyList<DateOnly> MonthGrid(int year, int month)
    {
        var first = new DateOnly(year, month, 1);
        var offset = ((int)first.DayOfWeek + 6) % 7; // lundi = 0
        var start = first.AddDays(-offset);
        return Enumerable.Range(0, 42).Select(start.AddDays).ToList();
    }
}

public sealed class CalendarWidget : IWidget
{
    private static readonly CultureInfo Fr = CultureInfo.GetCultureInfo("fr-FR");
    private readonly TextBlock _month;
    private readonly UniformGrid _days = new() { Columns = 7, Rows = 7 };
    private DateOnly _shown;

    public CalendarWidget(WidgetInstance instance)
    {
        Parts = new TextParts(instance, relative: true);
        Parts.Define("month", "Mois", new TextDefaults(15, FontWeights.Normal));
        Parts.Define("weekdays", "Jours de la semaine", new TextDefaults(12, FontWeights.Normal, 0.5));
        Parts.Define("days", "Jours", new TextDefaults(12, FontWeights.Normal));
        _month = Parts.Create("month");
        var header = new DockPanel { Margin = new Thickness(0, 0, 0, 6) };
        var prev = WidgetUi.IconButton("chevronLeft", "Mois précédent", () => Show(_shown.AddMonths(-1)));
        var next = WidgetUi.IconButton("chevronRight", "Mois suivant", () => Show(_shown.AddMonths(1)));
        DockPanel.SetDock(prev, Dock.Left);
        DockPanel.SetDock(next, Dock.Right);
        _month.HorizontalAlignment = HorizontalAlignment.Center;
        _month.VerticalAlignment = VerticalAlignment.Center;
        header.Children.Add(prev);
        header.Children.Add(next);
        header.Children.Add(_month);

        var root = new DockPanel();
        DockPanel.SetDock(header, Dock.Top);
        root.Children.Add(header);
        root.Children.Add(new Viewbox { Child = _days, Stretch = Stretch.Uniform });
        View = root;
        Show(Today());
    }

    public FrameworkElement View { get; }
    public TextParts Parts { get; }

    private static DateOnly Today() => DateOnly.FromDateTime(DateTime.Today);

    // le jour change rarement : on recalcule a l'ouverture du hub, sans minuterie
    public void Resume() => Show(Today());
    public void Pause() { }
    public FrameworkElement? CreateSettingsView() => null;
    public void ApplyOptions() { }

    private void Show(DateOnly month)
    {
        _shown = new DateOnly(month.Year, month.Month, 1);
        var title = _shown.ToString("MMMM yyyy", Fr);
        TextParts.SetText(_month, char.ToUpper(title[0], Fr) + title[1..]);
        _days.Children.Clear();
        Parts.Forget("weekdays");
        Parts.Forget("days");
        foreach (var h in new[] { "L", "M", "M", "J", "V", "S", "D" })
            _days.Children.Add(Cell(Parts.Create("weekdays", h), 1, false));
        var today = Today();
        foreach (var d in CalendarMath.MonthGrid(_shown.Year, _shown.Month))
            _days.Children.Add(Cell(Parts.Create("days", d.Day.ToString()), d.Month == _shown.Month ? 1 : 0.35, d == today));
    }

    // l'attenuation des jours hors du mois est sur la case : l'opacite reglee pour le texte ne l'efface pas
    private static FrameworkElement Cell(TextBlock text, double opacity, bool highlight)
    {
        text.HorizontalAlignment = HorizontalAlignment.Center;
        text.VerticalAlignment = VerticalAlignment.Center;
        return new Border
        {
            MinWidth = 26, MinHeight = 26, CornerRadius = new CornerRadius(13), Margin = new Thickness(1), Padding = new Thickness(3),
            Background = highlight ? new SolidColorBrush(WidgetUi.Accent) : Brushes.Transparent,
            Opacity = opacity, Child = text,
        };
    }
}
