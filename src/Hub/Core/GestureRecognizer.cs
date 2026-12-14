using System.Windows;

namespace Hub.Core;

public enum GestureResult { Gesture, Replay }

/// <summary>Mesure un glisse horizontal depuis le point d'appui et decide au relachement s'il ouvre le hub.</summary>
public sealed class GestureRecognizer
{
    public const double MinDistance = 120;   // px a 100 % de zoom
    public const double MaxDriftRatio = 0.5; // ecart vertical max = 50 % de l'horizontal
    public const int MaxDurationMs = 600;    // « glisse rapide »
    private const double DeadZone = 8;      // laisse passer les petits mouvements d'un clic normal

    private readonly double _scale;
    private Point? _start;
    private int _startTime;

    public GestureRecognizer(double scale) => _scale = scale;

    public void Press(Point p, int timeMs)
    {
        _start = p;
        _startTime = timeMs;
    }

    public static double PreviewProgress(Point start, Point cursor, double scale)
    {
        double dx = Math.Abs(cursor.X - start.X), dy = Math.Abs(cursor.Y - start.Y);
        if (dy > dx * MaxDriftRatio) return 0;
        return Math.Clamp((dx - DeadZone * scale) / ((MinDistance - DeadZone) * scale), 0, 1);
    }

    public GestureResult Release(Point p, int timeMs, bool requireQuick = true)
    {
        if (_start is not { } s) return GestureResult.Replay;
        _start = null;
        var duration = unchecked(timeMs - _startTime); // juste meme quand TickCount repasse en negatif
        var isGesture = (!requireQuick || duration <= MaxDurationMs) && PreviewProgress(s, p, _scale) >= 1;
        return isGesture ? GestureResult.Gesture : GestureResult.Replay;
    }
}
