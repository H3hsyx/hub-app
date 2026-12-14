using System.Windows;

namespace Hub.Core;

public enum TemplateKind { Columns, Balanced, Grid }

/// <summary>Une colonne d'un modele : largeur relative et types de widgets acceptes (null = tout le reste).</summary>
public sealed record TemplateColumn(double Weight, string[]? Types);

public sealed record LayoutTemplate(string Id, string Name, string Description, TemplateKind Kind,
                                    TemplateColumn[]? Columns = null, string[]? TopBar = null);

/// <summary>
/// Modeles d'agencement : rangent les widgets existants (quels qu'ils soient) sur l'ecran actuel.
/// Chaque widget a un poids de hauteur ; une colonne vide disparait et les autres s'elargissent.
/// </summary>
public static class LayoutTemplates
{
    private static readonly string[] Info = { "clock", "clockweather", "weather", "calendar", "music", "spotify", "spotify-lyrics", "spotify-lyrics", "timer", "pc", "system", "notes" };
    private static readonly string[] Order = { "clock", "clockweather", "weather", "calendar", "music", "spotify", "timer", "pc", "system", "notes", "youtube", "twitch", "launcher", "apps", "sites", "notifications" };
    private static readonly Dictionary<string, double> Weights = new()
    {
        ["clock"] = 1, ["clockweather"] = 1.9, ["weather"] = 1, ["calendar"] = 1.8, ["music"] = 1.8, ["spotify"] = 4, ["spotify-lyrics"] = 2.6, ["timer"] = 1.2, ["pc"] = 1.2, ["system"] = 1.4,
        ["notes"] = 1.1, ["youtube"] = 4, ["twitch"] = 1.8, ["launcher"] = 1.6, ["apps"] = 1, ["sites"] = 1, ["notifications"] = 2,
    };

    public static readonly LayoutTemplate[] All =
    {
        new("columns", "Trois colonnes", "Infos à gauche, vidéos au centre, raccourcis à droite", TemplateKind.Columns,
            new TemplateColumn[] { new(3, Info), new(6, new[] { "youtube" }), new(3, null) }),
        new("topbar", "Barre en haut", "Horloge, météo et raccourcis sur une ligne en haut", TemplateKind.Columns,
            new TemplateColumn[] { new(3, Info), new(6, new[] { "youtube" }), new(3, null) }, new[] { "clock", "clockweather", "weather", "apps", "sites" }),
        new("media", "Vidéos à gauche", "Grande zone vidéo à gauche, le reste sur deux colonnes", TemplateKind.Columns,
            new TemplateColumn[] { new(6, new[] { "youtube", "twitch" }), new(3, Info), new(3, null) }),
        new("balanced", "Colonnes équilibrées", "Quatre colonnes de même hauteur remplies au mieux", TemplateKind.Balanced),
        new("grid", "Grille", "Toutes les cartes de la même taille", TemplateKind.Grid),
    };

    public static double Weight(string type) => Weights.GetValueOrDefault(type, 1.2);

    private static int Rank(string type) { var i = Array.IndexOf(Order, type); return i < 0 ? Order.Length : i; }

    /// <summary>Position de chaque widget (unites WPF de l'ecran donne) ; les widgets gardent leur contenu et leurs reglages.</summary>
    public static Dictionary<WidgetInstance, Rect> Arrange(LayoutTemplate t, IReadOnlyList<WidgetInstance> widgets, Size screen)
    {
        var result = new Dictionary<WidgetInstance, Rect>();
        if (widgets.Count == 0 || screen.Width <= 0 || screen.Height <= 0) return result;
        var k = screen.Width / 2560;
        double gap = Math.Max(10, 16 * k), side = Math.Max(16, 32 * k), top = Math.Max(60, 80 * k); // en haut : place pour les boutons
        var area = new Rect(side, top, Math.Max(1, screen.Width - 2 * side), Math.Max(1, screen.Height - top - side));
        var ordered = widgets.OrderBy(w => Rank(w.Type)).ThenBy(w => w.Y).ToList(); // ordre stable et lisible

        switch (t.Kind)
        {
            case TemplateKind.Grid:
            {
                var cols = Math.Max(1, (int)Math.Ceiling(Math.Sqrt(ordered.Count * area.Width / area.Height)));
                var rows = (int)Math.Ceiling(ordered.Count / (double)cols);
                double cw = (area.Width - (cols - 1) * gap) / cols, rh = (area.Height - (rows - 1) * gap) / rows;
                for (var i = 0; i < ordered.Count; i++)
                    result[ordered[i]] = new Rect(area.X + i % cols * (cw + gap), area.Y + i / cols * (rh + gap), cw, rh);
                return result;
            }
            case TemplateKind.Balanced:
            {
                var columns = Enumerable.Range(0, Math.Min(4, ordered.Count)).Select(_ => new List<WidgetInstance>()).ToList();
                foreach (var w in ordered.OrderByDescending(w => Weight(w.Type)).ThenBy(w => Rank(w.Type)))
                    columns.MinBy(c => c.Sum(x => Weight(x.Type)))!.Add(w);
                Columns(columns.Select(c => (1.0, c.OrderBy(w => Rank(w.Type)).ThenBy(w => w.Y).ToList())).ToList(), area, gap, result);
                return result;
            }
            default:
            {
                var bar = new List<WidgetInstance>();
                var cols = t.Columns!.Select(c => (c, list: new List<WidgetInstance>())).ToList();
                foreach (var w in ordered)
                {
                    if (t.TopBar?.Contains(w.Type) == true && bar.Count < 5) { bar.Add(w); continue; }
                    var target = cols.FirstOrDefault(c => c.c.Types?.Contains(w.Type) == true);
                    if (target.list == null) target = cols.FirstOrDefault(c => c.c.Types == null);
                    (target.list ?? cols[^1].list).Add(w);
                }
                if (bar.Count > 0)
                {
                    var barHeight = (area.Height - gap) * 0.16;
                    Row(bar, new Rect(area.X, area.Y, area.Width, barHeight), gap, result);
                    area = new Rect(area.X, area.Y + barHeight + gap, area.Width, Math.Max(1, area.Height - barHeight - gap));
                }
                Columns(cols.Where(c => c.list.Count > 0).Select(c => (c.c.Weight, c.list)).ToList(), area, gap, result);
                return result;
            }
        }
    }

    private static void Columns(List<(double weight, List<WidgetInstance> list)> columns, Rect area, double gap, Dictionary<WidgetInstance, Rect> result)
    {
        if (columns.Count == 0) return;
        var free = area.Width - (columns.Count - 1) * gap;
        var total = columns.Sum(c => c.weight);
        var x = area.X;
        foreach (var (weight, list) in columns)
        {
            var width = free * weight / total;
            var avail = area.Height - (list.Count - 1) * gap;
            var sum = list.Sum(w => Weight(w.Type));
            var y = area.Y;
            foreach (var w in list)
            {
                var h = avail * Weight(w.Type) / sum;
                result[w] = new Rect(x, y, width, h);
                y += h + gap;
            }
            x += width + gap;
        }
    }

    private static void Row(List<WidgetInstance> list, Rect area, double gap, Dictionary<WidgetInstance, Rect> result)
    {
        var width = (area.Width - (list.Count - 1) * gap) / list.Count;
        for (var i = 0; i < list.Count; i++) result[list[i]] = new Rect(area.X + i * (width + gap), area.Y, width, area.Height);
    }
}
