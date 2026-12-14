using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;

namespace Hub.Widgets;

/// <summary>Petits elements visuels communs aux widgets (style de la maquette).</summary>
public static class WidgetUi
{
    /// <summary>Etat vide commun a tous les widgets : icone discrete, phrase courte, indication pour commencer.</summary>
    public static FrameworkElement EmptyState(string icon, string text, string? hint = null)
    {
        var panel = new System.Windows.Controls.StackPanel
        {
            HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(8, 12, 8, 12),
        };
        var glyph = Icons.Shape(icon, 26, new System.Windows.Media.SolidColorBrush(System.Windows.Media.Color.FromArgb(0x73, 0xFF, 0xFF, 0xFF)));
        glyph.HorizontalAlignment = HorizontalAlignment.Center;
        glyph.Margin = new Thickness(0, 0, 0, 8);
        panel.Children.Add(glyph);
        var title = Text(text, Hub.Windows.GlassTheme.BodySize, 0.85);
        title.FontWeight = FontWeights.SemiBold;
        title.TextAlignment = TextAlignment.Center;
        title.TextWrapping = TextWrapping.Wrap;
        panel.Children.Add(title);
        if (hint != null)
        {
            var h = Text(hint, Hub.Windows.GlassTheme.SecondarySize, 0.55);
            h.TextAlignment = TextAlignment.Center;
            h.TextWrapping = TextWrapping.Wrap;
            h.Margin = new Thickness(0, 3, 0, 0);
            panel.Children.Add(h);
        }
        return panel;
    }

    /// <summary>Fondu court quand un widget change de composition (Smart Resize) : pas de saut brusque.</summary>
    public static void Recompose(UIElement view)
    {
        if (!Hub.Windows.GlassTheme.Animations) return;
        view.BeginAnimation(UIElement.OpacityProperty, new System.Windows.Media.Animation.DoubleAnimation(0.55, 1, TimeSpan.FromMilliseconds(200))
            { EasingFunction = new System.Windows.Media.Animation.QuadraticEase(), FillBehavior = System.Windows.Media.Animation.FillBehavior.Stop });
    }

    public static readonly Color Ok = Color.FromRgb(0x2E, 0xCC, 0x71);
    public static readonly Color Warn = Color.FromRgb(0xF3, 0x9C, 0x12);
    public static readonly Color Crit = Color.FromRgb(0xE7, 0x4C, 0x3C);
    public static readonly Color Accent = Color.FromRgb(0x3F, 0xA9, 0xF5);

    public static TextBlock Text(string text, double size = 14, double opacity = 1) => new()
    {
        Text = text, FontSize = size, Foreground = Brushes.White, Opacity = opacity, TextTrimming = TextTrimming.CharacterEllipsis,
    };

    /// <summary>Met une icone au trait dans le bouton ; un nom inconnu (ex. « +1 ») reste du texte.</summary>
    public static void SetIcon(Button b, string icon) =>
        b.Content = Icons.Get(icon) == "M0,0" ? icon : Icons.Shape(icon, 14);

    /// <summary>Petit bouton rond en verre, le meme que ceux du lecteur Musique.</summary>
    public static Button IconButton(string icon, string tooltip, Action onClick)
    {
        var b = Hub.Windows.GlassMotion.Button(icon, tooltip, onClick, primary: false, () => Hub.Windows.GlassTheme.Animations);
        b.Width = b.Height = 32; // taille d'origine : les mises en page des widgets restent identiques
        b.FontSize = 13;
        SetIcon(b, icon); // gere aussi les libelles texte comme « +1 »
        return b;
    }
}
