namespace Hub.Core;

/// <summary>Copie profonde de l'aspect et des options d'un widget, pour que « Annuler » remette tout exactement.</summary>
public sealed class WidgetSnapshot
{
    private readonly WidgetStyle _style;
    private readonly Dictionary<string, string> _options;
    private readonly Dictionary<string, TextStyle> _texts;

    private WidgetSnapshot(WidgetInstance w)
    {
        _style = CopyStyle(w.Style);
        _options = new(w.Options);
        _texts = w.TextStyles.ToDictionary(kv => kv.Key, kv => kv.Value.Clone());
    }

    public static WidgetSnapshot Take(WidgetInstance w) => new(w);

    public void Restore(WidgetInstance w)
    {
        // on remet le contenu des objets existants : le widget garde ses references vers eux
        var s = CopyStyle(_style);
        w.Style.Background = s.Background;
        w.Style.Opacity = s.Opacity;
        w.Style.CornerRadius = s.CornerRadius;
        w.Style.Border = s.Border;
        w.Style.Shadow = s.Shadow;
        w.Style.LiquidGlass = s.LiquidGlass;
        w.Options.Clear();
        foreach (var kv in _options) w.Options[kv.Key] = kv.Value;
        w.TextStyles.Clear();
        foreach (var kv in _texts) w.TextStyles[kv.Key] = kv.Value.Clone();
    }

    private static WidgetStyle CopyStyle(WidgetStyle s) => new()
    {
        Background = s.Background, Opacity = s.Opacity, CornerRadius = s.CornerRadius, Border = s.Border, Shadow = s.Shadow, LiquidGlass = s.LiquidGlass,
    };
}
