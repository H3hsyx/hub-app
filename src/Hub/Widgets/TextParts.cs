using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using Hub.Core;

namespace Hub.Widgets;

/// <summary>
/// Parties de texte d'un widget : chaque partie a un aspect d'origine, et les reglages de l'utilisateur
/// (instance.TextStyles) s'appliquent par-dessus, a tous les elements de la partie.
/// </summary>
public sealed class TextParts
{
    private sealed record Part(string Id, string Label, TextDefaults Defaults, List<FrameworkElement> Elements);

    private readonly WidgetInstance _instance;
    private readonly List<Part> _parts = new();

    /// <param name="relative">widget dont le texte suit la taille de la carte (Viewbox) : tailles relatives</param>
    public TextParts(WidgetInstance instance, bool relative = false)
    {
        _instance = instance;
        Relative = relative;
    }

    public bool Relative { get; }
    public IReadOnlyList<(string Id, string Label)> All => _parts.Select(p => (p.Id, p.Label)).ToList();

    public void Define(string id, string label, TextDefaults defaults) => _parts.Add(new Part(id, label, defaults, new()));

    /// <summary>Partie « title » standard des widgets : petit titre gris en majuscules.</summary>
    /// <summary>En-tete standard des widgets : tuile coloree avec une icone, puis le titre (partie « title »).</summary>
    public FrameworkElement DefineHeader(string text, string icon, Color color) => DefineHeader(text, icon, color, out _, out _);

    public FrameworkElement DefineHeader(string text, string icon, Color color, out TextBlock title, out Border tile)
    {
        Define("title", "Titre", new TextDefaults(Hub.Windows.GlassTheme.HeaderSize, FontWeights.SemiBold));
        tile = new Border
        {
            Width = 22, Height = 22, CornerRadius = new CornerRadius(6), Margin = new Thickness(0, 0, 8, 0), VerticalAlignment = VerticalAlignment.Center,
            Background = new LinearGradientBrush(Lighten(color, 0.18), color, 90), // leger degrade, comme une icone d'appli
            Child = Icons.Shape(icon, 13, Brushes.White),
        };
        title = Create("title", text);
        title.VerticalAlignment = VerticalAlignment.Center;
        var header = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 0, 0, 10) };
        header.Children.Add(tile);
        header.Children.Add(title);
        return header;
    }

    private static Color Lighten(Color c, double amount) => Color.FromRgb(
        (byte)(c.R + (255 - c.R) * amount), (byte)(c.G + (255 - c.G) * amount), (byte)(c.B + (255 - c.B) * amount));

    public TextBlock Create(string id, string text = "")
    {
        var tb = new TextBlock { TextTrimming = TextTrimming.CharacterEllipsis };
        SetText(tb, text);
        Attach(id, tb);
        return tb;
    }

    /// <summary>Element cree ailleurs (cellule, ligne, zone de texte) : style et memorise.</summary>
    public void Attach(string id, FrameworkElement element)
    {
        var part = Find(id);
        part.Elements.Add(element);
        Apply(part, element);
    }

    /// <summary>Aspect actuel d'une partie (defauts + reglages), pour pre-remplir la fenetre de reglages.</summary>
    public ResolvedText Current(string id)
    {
        var part = Find(id);
        return TextStyleResolver.Resolve(part.Defaults, _instance.TextStyles.GetValueOrDefault(id));
    }

    public TextDefaults DefaultsOf(string id) => Find(id).Defaults;

    /// <summary>A appeler avant de reconstruire une liste d'elements (calendrier, notifications).</summary>
    public void Forget(string id) => Find(id).Elements.Clear();

    public void ApplyAll()
    {
        foreach (var p in _parts)
            foreach (var e in p.Elements) Apply(p, e);
    }

    /// <summary>Change le texte en respectant le reglage MAJUSCULES.</summary>
    public static void SetText(TextBlock tb, string text)
    {
        tb.Tag = text; // texte d'origine, pour pouvoir annuler les majuscules
        tb.Text = tb.GetValue(UpperProperty) is true ? text.ToUpper(System.Globalization.CultureInfo.CurrentCulture) : text;
    }

    private static readonly DependencyProperty UpperProperty =
        DependencyProperty.RegisterAttached("HubUpper", typeof(bool), typeof(TextParts), new PropertyMetadata(false));

    private Part Find(string id) =>
        _parts.FirstOrDefault(p => p.Id == id) ?? throw new ArgumentException($"Partie inconnue : {id}");

    private void Apply(Part part, FrameworkElement element)
    {
        var r = TextStyleResolver.Resolve(part.Defaults, _instance.TextStyles.GetValueOrDefault(part.Id));
        element.Visibility = r.Visible ? Visibility.Visible : Visibility.Collapsed;
        element.Opacity = r.Opacity;
        var brush = new SolidColorBrush(r.Color);
        brush.Freeze();
        switch (element)
        {
            case TextBlock tb:
                tb.FontFamily = r.Font;
                tb.FontSize = r.Size;
                tb.FontWeight = r.Weight;
                tb.FontStyle = r.Style;
                tb.Foreground = brush;
                tb.TextDecorations = r.Underline ? TextDecorations.Underline : null;
                tb.SetValue(UpperProperty, r.Upper);
                SetText(tb, tb.Tag as string ?? tb.Text);
                break;
            case Control c: // ex. zone de texte des notes : souligne et majuscules ignores
                c.FontFamily = r.Font;
                c.FontSize = r.Size;
                c.FontWeight = r.Weight;
                c.FontStyle = r.Style;
                c.Foreground = brush;
                if (c is TextBox box) box.CaretBrush = brush;
                break;
        }
    }
}
