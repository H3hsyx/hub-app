using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Shapes;
using System.Windows.Threading;

namespace Hub.Widgets;

/// <summary>Historique discret du niveau de la sortie Windows, actif uniquement pendant la lecture.</summary>
internal sealed class AudioVisualizer : StackPanel, IDisposable
{
    private readonly DispatcherTimer _timer = new() { Interval = TimeSpan.FromMilliseconds(50) };
    private readonly double[] _levels = new double[7];
    private readonly ScaleTransform[] _bars = new ScaleTransform[7];
    private AudioEndpoint? _audio;
    private int _samples;

    public AudioVisualizer()
    {
        Orientation = Orientation.Horizontal;
        VerticalAlignment = VerticalAlignment.Center;
        ToolTip = "Niveau sonore de la sortie Windows";
        IsHitTestVisible = false;
        for (int i = 0; i < _bars.Length; i++)
        {
            _bars[i] = new ScaleTransform(1, 0.1);
            Children.Add(new Rectangle
            {
                Width = 2.5, Height = 14, RadiusX = 1.25, RadiusY = 1.25, Margin = new Thickness(1.5, 0, 1.5, 0),
                Fill = new SolidColorBrush(Color.FromArgb(150, 255, 255, 255)),
                RenderTransformOrigin = new Point(0.5, 0.5), RenderTransform = _bars[i],
            });
        }
        _timer.Tick += (_, _) => Sample();
    }

    public void SetRunning(bool running)
    {
        if (_timer.IsEnabled == running) return;
        if (running)
        {
            _audio = new AudioEndpoint(withMeter: true);
            _timer.Start();
        }
        else
        {
            _timer.Stop();
            _audio?.Dispose();
            _audio = null;
            Array.Clear(_levels);
            foreach (var bar in _bars)
            {
                bar.BeginAnimation(ScaleTransform.ScaleYProperty, null);
                bar.ScaleY = 0.1;
            }
        }
    }

    private void Sample()
    {
        if (++_samples % 60 == 0)
        {
            _audio?.Dispose();
            _audio = new AudioEndpoint(withMeter: true);
        }
        Array.Copy(_levels, 1, _levels, 0, _levels.Length - 1);
        _levels[^1] = Math.Sqrt(Math.Clamp(_audio?.PeakLevel ?? 0, 0, 1));
        for (int i = 0; i < _bars.Length; i++)
        {
            var target = 0.1 + 0.9 * _levels[i];
            var from = _bars[i].ScaleY;
            _bars[i].ScaleY = target;
            _bars[i].BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(from, target, TimeSpan.FromMilliseconds(70)) { FillBehavior = FillBehavior.Stop });
        }
    }

    public void Dispose() => SetRunning(false);
}
