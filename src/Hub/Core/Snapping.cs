using System.Windows;

namespace Hub.Core;

/// <summary>Resultat du magnetisme : rectangle aligne et lignes guides a afficher (positions en unites WPF).</summary>
public sealed record SnapResult(Rect Rect, IReadOnlyList<double> VerticalGuides, IReadOnlyList<double> HorizontalGuides);

/// <summary>
/// Grille magnetique du mode edition : les bords d'une carte s'accrochent aux bords des autres cartes
/// (alignes ou separes de l'ecart standard), a leur centre et aux marges de l'ecran.
/// </summary>
public static class Snapping
{
    public static SnapResult Snap(Rect moving, IEnumerable<Rect> others, Size viewport, bool resize,
                                  double gap = 16, double margin = 16, double threshold = 10)
    {
        var list = others.ToList();
        // positions possibles pour un bord gauche/haut (« start »), droit/bas (« end ») et le centre
        var xs = Targets(list.Select(o => (o.Left, o.Right)), viewport.Width, gap, margin);
        var ys = Targets(list.Select(o => (o.Top, o.Bottom)), viewport.Height, gap, margin);
        var cx = list.Select(o => o.Left + o.Width / 2).Append(viewport.Width / 2).ToList();
        var cy = list.Select(o => o.Top + o.Height / 2).ToList();

        var (dx, gx) = resize
            ? Best(new[] { (moving.Right, xs.ends) }, threshold)
            : Best(new[] { (moving.Left, xs.starts), (moving.Right, xs.ends), (moving.Left + moving.Width / 2, cx) }, threshold);
        var (dy, gy) = resize
            ? Best(new[] { (moving.Bottom, ys.ends) }, threshold)
            : Best(new[] { (moving.Top, ys.starts), (moving.Bottom, ys.ends), (moving.Top + moving.Height / 2, cy) }, threshold);

        var r = resize
            ? new Rect(moving.X, moving.Y, Math.Max(1, moving.Width + dx), Math.Max(1, moving.Height + dy))
            : new Rect(moving.X + dx, moving.Y + dy, moving.Width, moving.Height);
        return new SnapResult(r, gx is { } vx ? new[] { vx } : Array.Empty<double>(), gy is { } hy ? new[] { hy } : Array.Empty<double>());
    }

    private static (List<double> starts, List<double> ends) Targets(IEnumerable<(double start, double end)> edges, double size, double gap, double margin)
    {
        var starts = new List<double> { margin };
        var ends = new List<double> { size - margin };
        foreach (var (start, end) in edges)
        {
            starts.Add(start);          // aligne sur le bord gauche/haut de l'autre
            starts.Add(end + gap);      // juste apres l'autre, avec l'ecart standard
            ends.Add(end);              // aligne sur le bord droit/bas de l'autre
            ends.Add(start - gap);      // juste avant l'autre
        }
        return (starts, ends);
    }

    /// <summary>Plus petit decalage sous le seuil parmi tous les couples (position, cibles) ; guide = cible retenue.</summary>
    private static (double delta, double? guide) Best(IEnumerable<(double value, List<double> targets)> pairs, double threshold)
    {
        double best = double.MaxValue;
        double? guide = null;
        foreach (var (value, targets) in pairs)
            foreach (var t in targets)
            {
                var d = t - value;
                if (Math.Abs(d) <= threshold && Math.Abs(d) < Math.Abs(best)) { best = d; guide = t; }
            }
        return guide == null ? (0, null) : (best, guide);
    }

    /// <summary>Deux cartes qui se recouvrent (plus qu'un pixel) : signale en mode edition.</summary>
    public static bool Overlaps(Rect a, Rect b)
    {
        var i = Rect.Intersect(a, b);
        return !i.IsEmpty && i.Width > 1 && i.Height > 1;
    }
}

/// <summary>Etat de la disposition a un instant : quelles cartes et ou (pour annuler / retablir).</summary>
public sealed record LayoutSnapshot(IReadOnlyList<(WidgetInstance Widget, WidgetPlacement? Placement, double X, double Y, double W, double H)> Items)
{
    public static LayoutSnapshot Capture(IEnumerable<WidgetInstance> widgets) =>
        new(widgets.Select(w => (w, w.Placement, w.X, w.Y, w.W, w.H)).ToList());

    public bool SameAs(LayoutSnapshot other) => Items.SequenceEqual(other.Items);
}

/// <summary>Historique annuler / retablir des changements de disposition (deplacer, redimensionner, ajouter, retirer, modele).</summary>
public sealed class LayoutHistory
{
    private readonly Stack<LayoutSnapshot> _undo = new(), _redo = new();
    private LayoutSnapshot _current;
    private const int Max = 50;

    public LayoutHistory(LayoutSnapshot initial) => _current = initial;

    public bool CanUndo => _undo.Count > 0;
    public bool CanRedo => _redo.Count > 0;

    /// <summary>A appeler apres chaque changement : l'etat precedent devient annulable.</summary>
    public void Commit(LayoutSnapshot now)
    {
        if (now.SameAs(_current)) return;
        _undo.Push(_current);
        if (_undo.Count > Max) { var keep = _undo.Take(Max).Reverse().ToList(); _undo.Clear(); foreach (var s in keep) _undo.Push(s); }
        _redo.Clear();
        _current = now;
    }

    public LayoutSnapshot? Undo()
    {
        if (!CanUndo) return null;
        _redo.Push(_current);
        return _current = _undo.Pop();
    }

    public LayoutSnapshot? Redo()
    {
        if (!CanRedo) return null;
        _undo.Push(_current);
        return _current = _redo.Pop();
    }

    /// <summary>Remet chaque carte a sa place ; renvoie les cartes a remettre (retirees depuis) et a enlever (ajoutees depuis).</summary>
    public static (List<WidgetInstance> toAdd, List<WidgetInstance> toRemove) Restore(LayoutSnapshot snap, IList<WidgetInstance> current)
    {
        var wanted = snap.Items.Select(i => i.Widget).ToList();
        var toRemove = current.Where(w => !wanted.Contains(w)).ToList();
        var toAdd = wanted.Where(w => !current.Contains(w)).ToList();
        foreach (var (w, p, x, y, width, height) in snap.Items) { w.Placement = p; w.X = x; w.Y = y; w.W = width; w.H = height; }
        return (toAdd, toRemove);
    }
}
