using System.Windows;
using System.Windows.Media;

namespace Hub.Core;

public interface IWidget
{
    FrameworkElement View { get; }
    /// <summary>Hub ouvert : demarre ses minuteries et sources.</summary>
    void Resume();
    /// <summary>Hub ferme : plus aucun travail.</summary>
    void Pause();
    /// <summary>Reglages propres au widget (ecrit dans instance.Options) ; null si aucun.</summary>
    FrameworkElement? CreateSettingsView();
    /// <summary>Relit instance.Options apres reglage.</summary>
    void ApplyOptions();
    /// <summary>Parties de texte personnalisables ; null si le widget n en a pas.</summary>
    Hub.Widgets.TextParts? Parts => null;
}

/// <summary>Le widget a modifie lui-meme ses Options (ex. texte des notes) : le hub doit sauvegarder.</summary>
public interface IWidgetChanged
{
    event Action? Changed;
}

/// <summary>Taille de presentation d'un widget (Smart Resize).</summary>
public enum WidgetSizeClass { Compact, Medium, Large }

public readonly record struct WidgetShape(WidgetSizeClass Size, bool Horizontal, bool Vertical, bool Banner = false)
{
    /// <summary>
    /// Classe selon la taille du contenu ; l'hysteresis (8 unites) evite les allers-retours
    /// quand on redimensionne autour d'un seuil.
    /// </summary>
    public static WidgetShape Of(double width, double height, WidgetShape? previous = null)
    {
        double h = previous.HasValue ? 8 : 0;
        bool WasAtLeast(WidgetSizeClass c) => previous is { } q && q.Size >= c;
        var compactLimit = WasAtLeast(WidgetSizeClass.Medium) ? 150 - h : 150 + h;
        var largeW = WasAtLeast(WidgetSizeClass.Large) ? 440 - h : 440 + h;
        var largeH = WasAtLeast(WidgetSizeClass.Large) ? 300 - h : 300 + h;
        var size = Math.Min(width, height) < compactLimit || width < 200 ? WidgetSizeClass.Compact
                 : width >= largeW && height >= largeH ? WidgetSizeClass.Large
                 : WidgetSizeClass.Medium;
        return new WidgetShape(size, width > height * 1.6, height > width * 1.4, width > height * 3); // bandeau : tres large et bas
    }
}

/// <summary>Widget qui change sa composition selon la place disponible (pas seulement sa taille).</summary>
public interface IWidgetAdaptive
{
    void SetShape(WidgetShape shape);
}

public interface IWidgetVisuals
{
    Color? AccentColor { get; }
    event Action? AccentChanged;
    void SetAdvancedGraphics(bool enabled);
}
