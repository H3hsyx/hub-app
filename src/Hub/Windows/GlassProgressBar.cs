using System.Windows;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;

namespace Hub.Windows;

internal sealed class GlassProgressBar : FrameworkElement
{
    private static readonly DependencyProperty ProgressProperty = DependencyProperty.Register(
        nameof(Progress), typeof(double), typeof(GlassProgressBar), new FrameworkPropertyMetadata(0.0, FrameworkPropertyMetadataOptions.AffectsRender));
    private bool _advanced = true;
    private Color _accent = Colors.White;
    private Action<double>? _seek, _preview;

    /// <summary>Rend la barre cliquable et glissable : <paramref name="preview"/> pendant le glisser, <paramref name="seek"/> au lacher (0-1).</summary>
    public void EnableSeeking(Action<double> seek, Action<double>? preview = null)
    {
        _seek = seek;
        _preview = preview;
        Cursor = Cursors.Hand;
        ToolTip = "Clique ou glisse pour avancer dans le morceau";
    }

    public bool IsDragging => IsMouseCaptured;

    private double FractionAt(MouseEventArgs e) => ActualWidth > 5 ? Math.Clamp((e.GetPosition(this).X - 2.5) / (ActualWidth - 5), 0, 1) : 0;

    private void Drag(MouseEventArgs e)
    {
        var f = FractionAt(e);
        BeginAnimation(ProgressProperty, null);
        Progress = f;
        _preview?.Invoke(f);
    }

    protected override void OnMouseLeftButtonDown(MouseButtonEventArgs e)
    {
        if (_seek == null) return;
        e.Handled = true; // ne deplace pas le widget
        CaptureMouse();
        Drag(e);
    }

    protected override void OnMouseMove(MouseEventArgs e) { if (IsMouseCaptured) Drag(e); }

    protected override void OnMouseLeftButtonUp(MouseButtonEventArgs e)
    {
        if (!IsMouseCaptured) return;
        e.Handled = true;
        var f = FractionAt(e);
        ReleaseMouseCapture();
        _seek?.Invoke(f);
    }

    protected override void OnMouseEnter(MouseEventArgs e) => InvalidateVisual();
    protected override void OnMouseLeave(MouseEventArgs e) => InvalidateVisual();

    public double Progress
    {
        get => (double)GetValue(ProgressProperty);
        private set => SetValue(ProgressProperty, value);
    }

    public void SetAppearance(Color? accent, bool advanced)
    {
        var color = accent ?? Colors.White;
        if (_accent == color && _advanced == advanced) return;
        _accent = color;
        _advanced = advanced;
        if (!advanced) BeginAnimation(ProgressProperty, null);
        InvalidateVisual();
    }

    public void SetProgress(double progress, bool animate)
    {
        if (IsMouseCaptured) return; // l'utilisateur est en train de glisser
        if (!double.IsFinite(progress)) progress = 0;
        progress = Math.Clamp(progress, 0, 1);
        var previousTarget = (double)GetAnimationBaseValue(ProgressProperty);
        if (animate && previousTarget == progress) return;
        var from = Progress;
        Progress = progress;
        BeginAnimation(ProgressProperty, animate && _advanced && Math.Abs(progress - from) < 0.1 && Hub.Windows.GlassTheme.Animations
            ? new DoubleAnimation(from, progress, TimeSpan.FromMilliseconds(920)) { FillBehavior = FillBehavior.Stop }
            : null);
    }

    protected override void OnRender(DrawingContext dc)
    {
        if (ActualWidth < 7 || ActualHeight < 4) return;
        if (_seek != null) dc.DrawRectangle(Brushes.Transparent, null, new Rect(RenderSize)); // toute la hauteur est cliquable
        var center = ActualHeight / 2;
        var track = new Rect(2.5, center - 1.5, ActualWidth - 5, 3);
        dc.DrawRoundedRectangle(new SolidColorBrush(Color.FromArgb(63, 16, 20, 32)), null,
            new Rect(track.X, center - 1.9, track.Width, 4), 2, 2);
        dc.DrawRoundedRectangle(new SolidColorBrush(Color.FromArgb(46, 255, 255, 255)), null, track, 1.5, 1.5);
        if (Progress <= 0) return;
        track.Width *= Progress;
        var tip = new Point(track.Right, center);
        var light = Color.FromRgb((byte)(110 + _accent.R * 0.57), (byte)(110 + _accent.G * 0.57), (byte)(110 + _accent.B * 0.57));
        if (_advanced)
        {
            dc.DrawRoundedRectangle(new SolidColorBrush(Color.FromArgb(27, light.R, light.G, light.B)), null,
                new Rect(track.X, center - 3.5, track.Width, 7), 3.5, 3.5);
            var glow = new RadialGradientBrush(Color.FromArgb(125, light.R, light.G, light.B),
                Color.FromArgb(0, light.R, light.G, light.B));
            dc.DrawEllipse(glow, null, tip, 12, 6);
        }
        Brush fill = _advanced ? new LinearGradientBrush(light, Colors.White, 0) : Brushes.White;
        dc.DrawRoundedRectangle(fill, null, track, 1.5, 1.5);
        var knob = (_advanced ? 2.8 : 2) * (_seek != null && (IsMouseOver || IsMouseCaptured) ? 1.8 : 1); // pastille plus grosse au survol
        dc.DrawEllipse(Brushes.White, null, tip, knob, knob);
    }
}
