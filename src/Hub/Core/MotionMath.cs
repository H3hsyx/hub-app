using System.Windows;

namespace Hub.Core;

/// <summary>Calculs des animations du hub (purs, testes) : ordre d'apparition et parallaxe.</summary>
public static class MotionMath
{
    /// <summary>
    /// Delai d'apparition de chaque carte (ms) dans l'ordre de lecture : de haut en bas, puis de gauche a droite.
    /// Les cartes dont le haut est a moins de 40 unites sont sur la meme « ligne ». Plafonne pour ne jamais faire attendre.
    /// </summary>
    public static double[] Stagger(IReadOnlyList<Rect> cards, double stepMs = 35, double maxMs = 280)
    {
        // lignes : on parcourt du haut vers le bas ; une carte a moins de 40 sous le debut de la ligne en fait partie
        var byTop = cards.Select((r, i) => (r, i)).OrderBy(c => c.r.Top).ToList();
        var order = new List<int>();
        for (var start = 0; start < byTop.Count;)
        {
            var end = start;
            while (end < byTop.Count && byTop[end].r.Top - byTop[start].r.Top < 40) end++;
            order.AddRange(byTop.Skip(start).Take(end - start).OrderBy(c => c.r.Left).Select(c => c.i));
            start = end;
        }
        var delays = new double[cards.Count];
        for (var rank = 0; rank < order.Count; rank++) delays[order[rank]] = Math.Min(rank * stepMs, maxMs);
        return delays;
    }

    /// <summary>
    /// Decalage de parallaxe : les cartes glissent tres legerement a l'oppose de la souris (au plus <paramref name="depth"/>),
    /// ce qui donne de la profondeur sans gener la lecture.
    /// </summary>
    public static Vector Parallax(Point mouse, Size screen, double depth = 3)
    {
        if (screen.Width <= 0 || screen.Height <= 0) return new Vector();
        var nx = Math.Clamp(mouse.X / screen.Width * 2 - 1, -1, 1);
        var ny = Math.Clamp(mouse.Y / screen.Height * 2 - 1, -1, 1);
        return new Vector(-nx * depth, -ny * depth);
    }
}
