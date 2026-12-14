using System.Windows;
using Hub.Core;

namespace Hub.Windows;

/// <summary>
/// Design system partage : toutes les valeurs du verre et de l'interface au meme endroit.
/// Les reglages globaux du hub (opacite, reflets, refraction, ombres, arrondi, animations) passent par ici.
/// </summary>
public static class GlassTheme
{
    // echelle d'espacement en multiples de 4
    public const double Space1 = 4, Space2 = 8, Space3 = 12, Space4 = 16, Space5 = 20;
    public const double CardPadding = Space4, WidgetGap = Space4, InnerRadius = 12;
    // typographie
    public const double HeaderSize = 13, BodySize = 14, SecondarySize = 12, MetaSize = 11, TitleSize = 18;
    public static readonly System.Windows.Media.FontFamily Font = new("Segoe UI Variable Text, Segoe UI");

    private static HubSettings _s = new();

    /// <summary>Change a chaque modification des reglages : les cartes se redessinent.</summary>
    public static event Action? Changed;

    public static void Apply(HubSettings settings)
    {
        _s = settings;
        Changed?.Invoke();
    }

    /// <summary>Arrondi des cartes qui n'ont pas d'arrondi personnalise.</summary>
    public static double Radius => Math.Clamp(_s.GlassCornerRadius, 0, 40);
    /// <summary>Multiplicateur de la teinte du verre (1 = valeur d'origine).</summary>
    public static double Opacity => Math.Clamp(_s.GlassOpacity, 0, 1) * 2;
    public static double Refraction => Math.Clamp(_s.GlassRefraction, 0, 1);
    public static double Reflections => Math.Clamp(_s.GlassReflections, 0, 1);
    public static double Shadows => Math.Clamp(_s.GlassShadows, 0, 1);

    /// <summary>Animations autorisees : reglage du hub ET preference Windows (accessibilite).</summary>
    public static bool Animations => !_s.ReduceMotion && SystemParameters.ClientAreaAnimation;

    /// <summary>Niveaux de qualite : regle d'un coup les effets couteux.</summary>
    public static void ApplyQuality(HubSettings s, string quality)
    {
        s.Quality = quality;
        switch (quality)
        {
            case "Economie":
                s.AdvancedGraphics = false; s.GlassRefraction = 0; s.GlassReflections = 0.4; s.BlurRadius = Math.Min(s.BlurRadius, 25);
                break;
            case "Ultra":
                s.AdvancedGraphics = true; s.GlassRefraction = 1; s.GlassReflections = 1;
                break;
            default:
                s.AdvancedGraphics = true; s.GlassRefraction = 0.6; s.GlassReflections = 0.75;
                break;
        }
    }
}
