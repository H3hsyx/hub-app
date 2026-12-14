using System.Text.Json.Serialization;

namespace Hub.Core;

public sealed class HubLayout
{
    public List<WidgetInstance> Widgets { get; set; } = new();
    public HubSettings Settings { get; set; } = new();

    public static HubLayout Default() => new()
    {
        Widgets = { new WidgetInstance { Type = "clock", X = 0.4, Y = 0.08, W = 0.2, H = 0.14 } }
    };
}

public sealed class WidgetInstance
{
    public Guid Id { get; set; } = Guid.NewGuid();
    public string Type { get; set; } = "";
    // Fractions du format historique, utilisees si aucun placement natif n'a ete sauvegarde.
    public double X { get; set; }
    public double Y { get; set; }
    public double W { get; set; }
    public double H { get; set; }
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public WidgetPlacement? Placement { get; set; }
    public WidgetStyle Style { get; set; } = new();
    public Dictionary<string, string> Options { get; set; } = new();
    // reglages de texte par partie (id de partie -> style) ; absent = aspect d origine
    public Dictionary<string, TextStyle> TextStyles { get; set; } = new();
}

/// <summary>
/// Position relative a l'espace libre et dimensions preferees en unites WPF,
/// avec la taille de l'ecran ou la carte a ete rangee (0 = inconnue) pour rapetisser l'agencement sur un plus petit ecran.
/// </summary>
public readonly record struct WidgetPlacement(double AnchorX, double AnchorY, double WidthDip, double HeightDip,
                                              double ViewportWidth = 0, double ViewportHeight = 0);

public sealed class WidgetStyle
{
    public bool? LiquidGlass { get; set; }
    public string Background { get; set; } = "#FFFFFF";
    public double Opacity { get; set; } = 0.08;
    public double CornerRadius { get; set; } = 18;
    public bool Border { get; set; } = true;
    public bool Shadow { get; set; }
}

public sealed class HubSettings
{
    public bool AdvancedGraphics { get; set; } = true;
    public double BlurRadius { get; set; } = 40;
    public double Dim { get; set; } = 0.35;
    public string OpenHotkey { get; set; } = "Win+Alt+H";
    public string GestureButton { get; set; } = "Middle"; // clic du milieu par defaut : le clic droit garde son menu
    public double ButtonOffsetX { get; set; } = 0;
    public bool ShowTaskbarButton { get; set; }           // carre bleu sur la barre des taches (cache par defaut)
    // design system global du verre (voir GlassTheme)
    public string Quality { get; set; } = "Equilibre";
    public double GlassOpacity { get; set; } = 0.5;      // 0.5 = teinte d'origine
    public double GlassRefraction { get; set; } = 0.8;
    public double GlassReflections { get; set; } = 0.8;
    public double GlassShadows { get; set; } = 1;
    public double GlassCornerRadius { get; set; } = 22;
    public bool ReduceMotion { get; set; }
    public bool Snap { get; set; } = true;               // grille magnetique et guides en mode edition
    public bool FirstRunDone { get; set; }
    public bool AutoUpdate { get; set; } = true;         // proposer les nouvelles versions               // premier lancement : demarrage auto + message d'accueil
}
