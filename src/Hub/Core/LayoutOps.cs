namespace Hub.Core;

public static class LayoutOps
{
    /// <summary>Copie independante (style, options, styles de texte), decalee, ajoutee devant les autres.</summary>
    public static WidgetInstance Duplicate(HubLayout layout, WidgetInstance source)
    {
        var copy = new WidgetInstance
        {
            Type = source.Type,
            X = source.X + 0.02, Y = source.Y + 0.02, W = source.W, H = source.H,
            Placement = source.Placement is { } p ? p with
            {
                AnchorX = Math.Clamp(p.AnchorX + 0.02, 0, 1),
                AnchorY = Math.Clamp(p.AnchorY + 0.02, 0, 1),
            } : null,
            Style = new WidgetStyle
            {
                Background = source.Style.Background, Opacity = source.Style.Opacity, CornerRadius = source.Style.CornerRadius,
                Border = source.Style.Border, Shadow = source.Style.Shadow,
                LiquidGlass = source.Style.LiquidGlass,
            },
            Options = new(source.Options),
            TextStyles = source.TextStyles.ToDictionary(kv => kv.Key, kv => kv.Value.Clone()),
        };
        Geometry.Clamp(copy);
        layout.Widgets.Add(copy);
        return copy;
    }

    /// <summary>L'ordre de la liste est l'ordre d'empilement : le dernier est devant.</summary>
    public static void BringToFront(HubLayout layout, WidgetInstance w)
    {
        if (!layout.Widgets.Remove(w)) return;
        layout.Widgets.Add(w);
    }
}
