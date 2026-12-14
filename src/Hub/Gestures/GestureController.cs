using System.Windows;
using System.Windows.Threading;
using Hub.Core;
using Hub.Interop;
using Hub.Windows;

namespace Hub.Gestures;

/// <summary>
/// Relie le hook souris au hub. Le clic est retenu sur le bureau ou la barre des taches le temps de reconnaitre le geste.
/// </summary>
public sealed class GestureController : IDisposable
{
    private readonly HubWindow _hub;
    private readonly MouseHook _hook = new();
    private readonly DispatcherTimer _previewTimer;
    private GestureRecognizer? _pending;
    private Point _pressAt;
    private Point _previewOrigin;
    private double _previewScale;
    private bool _previewMoved;

    public GestureController(HubWindow hub)
    {
        _hub = hub;
        _previewTimer = new DispatcherTimer(DispatcherPriority.Render, hub.Dispatcher) { Interval = TimeSpan.FromMilliseconds(16) };
        _previewTimer.Tick += UpdatePreview;
        ApplySettings();
        _hub.SettingsChanged += ApplySettings;
        _hook.Pressed = OnPressed;
        _hook.Released = OnReleased;
    }

    private void ApplySettings() =>
        _hook.Button = _hub.Settings.GestureButton == "Middle" ? HookButton.Middle : HookButton.Right;

    private bool OnPressed(HookButton button, Point p)
    {
        _pending = null;
        if (_hub.IsOpen || !GestureSurface.IsSurface(MouseHook.RootClassAt(p))) return false; // ailleurs : rien ne change
        var scale = Native.SystemScale(); // le hub cache ne connait pas encore son zoom
        _pending = new GestureRecognizer(scale);
        _pending.Press(p, Environment.TickCount);
        _pressAt = p;
        if (button == HookButton.Middle) _hub.Dispatcher.BeginInvoke(() => StartPreview(p, scale));
        return true;
    }

    private bool OnReleased(HookButton button, Point p)
    {
        if (_pending is not { } recognizer) return false;
        _pending = null;
        var pressAt = _pressAt;
        var opensHub = recognizer.Release(p, Environment.TickCount, requireQuick: button == HookButton.Right) == GestureResult.Gesture;
        // hors du callback du hook : Windows retire un hook qui met trop de temps a repondre
        if (button == HookButton.Middle)
            _hub.Dispatcher.BeginInvoke(() => FinishPreview(pressAt, p, opensHub));
        else if (opensHub)
            _hub.Dispatcher.BeginInvoke(_hub.Open);
        else
            _hub.Dispatcher.BeginInvoke(() => MouseHook.Replay(button, pressAt, p));
        return true;
    }

    private void StartPreview(Point origin, double scale)
    {
        _previewOrigin = origin;
        _previewScale = scale;
        _previewMoved = false;
        if (!_hub.IsOpen) _previewTimer.Start();
    }

    // On lit la souris a la cadence de rendu, seulement pendant l'appui, sans charger le hook global.
    private void UpdatePreview(object? sender, EventArgs e)
    {
        if (_hub.IsOpen || Native.CursorPosition() is not { } cursor)
        {
            _previewTimer.Stop();
            _hub.CancelGesturePreview();
            return;
        }

        var progress = GestureRecognizer.PreviewProgress(_previewOrigin, cursor, _previewScale);
        _previewMoved |= progress > 0;
        _hub.PreviewGesture(_previewOrigin, progress);
    }

    private void FinishPreview(Point origin, Point cursor, bool opensHub)
    {
        _previewTimer.Stop();
        if (_hub.IsOpen) return;
        if (opensHub)
        {
            _hub.OpenFromGesture(origin);
            return;
        }

        _hub.CancelGesturePreview();
        if (!_previewMoved && GestureRecognizer.PreviewProgress(origin, cursor, _previewScale) == 0)
            MouseHook.Replay(HookButton.Middle, origin, cursor);
    }

    public void Dispose()
    {
        _previewTimer.Stop();
        _hub.SettingsChanged -= ApplySettings;
        _hook.Dispose();
    }
}
