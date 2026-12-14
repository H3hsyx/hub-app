using System.Windows;
using System.Windows.Media;

namespace Hub.Core;

/// <summary>Reglages de l'utilisateur pour une partie de texte ; null = valeur par defaut de la partie.</summary>
public sealed class TextStyle
{
    public string? Font { get; set; }
    public double? Size { get; set; }
    public bool? Bold { get; set; }
    public bool? Italic { get; set; }
    public bool? Underline { get; set; }
    public bool? Upper { get; set; }
    public string? Color { get; set; }
    public double? Opacity { get; set; }
    public bool? Visible { get; set; }

    public TextStyle Clone() => (TextStyle)MemberwiseClone(); // que des valeurs simples : copie complete
}

/// <summary>Aspect d'origine d'une partie, defini par le widget.</summary>
public sealed record TextDefaults(double Size, FontWeight Weight, double Opacity = 1, bool Upper = false);

public sealed record ResolvedText(FontFamily Font, double Size, FontWeight Weight, FontStyle Style, bool Underline,
                                  bool Upper, Color Color, double Opacity, bool Visible);

public static class TextStyleResolver
{
    public const double MinSize = 8, MaxSize = 96;
    private static readonly FontFamily DefaultFont = new("Segoe UI");

    /// <summary>Valeurs absurdes ou illisibles -> valeur par defaut de la partie, jamais d'exception.</summary>
    public static ResolvedText Resolve(TextDefaults d, TextStyle? s) => new(
        string.IsNullOrWhiteSpace(s?.Font) ? DefaultFont : new FontFamily(s.Font),
        s?.Size is { } size && size >= MinSize && size <= MaxSize ? size : d.Size,
        s?.Bold switch { true => FontWeights.Bold, false => FontWeights.Normal, null => d.Weight },
        s?.Italic == true ? FontStyles.Italic : FontStyles.Normal,
        s?.Underline == true,
        s?.Upper ?? d.Upper,
        ParseColor(s?.Color) ?? Colors.White,
        Math.Clamp(s?.Opacity ?? d.Opacity, 0.2, 1),
        s?.Visible ?? true);

    public static Color? ParseColor(string? s)
    {
        if (string.IsNullOrWhiteSpace(s)) return null;
        // « sc#1 » leve InvalidOperationException (pas FormatException) : on attrape tout, une couleur ne doit jamais planter
        try { return (Color)ColorConverter.ConvertFromString(s); }
        catch (Exception) { return null; }
    }

    /// <summary>Valeur a enregistrer quand on desactive « gras » : retour a l'epaisseur d'origine (fine, demi-grasse…).</summary>
    public static bool? BoldOff(FontWeight defaultWeight) => defaultWeight == FontWeights.Bold ? false : null;
}
