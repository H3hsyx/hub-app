namespace Hub.Core;

public static class GestureSurface
{
    // bureau (fond d'ecran) et barres des taches : les seuls endroits ou le geste est actif
    private static readonly HashSet<string> Surfaces = new() { "Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd" };

    public static bool IsSurface(string rootClassName) => Surfaces.Contains(rootClassName);
}
