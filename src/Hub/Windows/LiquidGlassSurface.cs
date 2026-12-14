using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Animation;
using Hub.Core;

namespace Hub.Windows;

/// <summary>Matériau partagé. Seul le biseau réfracte le fond, les reflets restent indépendants du contenu.</summary>
public sealed class LiquidGlassSurface : FrameworkElement
{
    private static readonly DependencyProperty HighlightProperty = DependencyProperty.Register(
        "Highlight", typeof(double), typeof(LiquidGlassSurface),
        new FrameworkPropertyMetadata(0.0, FrameworkPropertyMetadataOptions.AffectsRender));

    private WidgetStyle _style = new();
    private GlassBackdrop? _backdrop;
    private GlassRefraction? _refraction;
    private Rect _sample;
    private DrawingGroup? _body;
    private Size _bodySize;
    private Point _pointer;
    private bool _pointerInside;
    private bool _advanced;

    public LiquidGlassSurface() => IsHitTestVisible = false;

    public double CornerRadius => _style.CornerRadius == 18 ? GlassTheme.Radius : Math.Clamp(_style.CornerRadius, 0, 40); // 18 = arrondi par defaut : celui du theme

    public void ApplyStyle(WidgetStyle style)
    {
        _style = style;
        InvalidateBody();
    }

    public void SetPointer(Point? position)
    {
        if (!_advanced) return;
        if (position is { } point)
        {
            _pointer = point;
            InvalidateVisual();
        }

        bool inside = position.HasValue;
        if (_pointerInside == inside) return;
        _pointerInside = inside;
        var previous = (double)GetValue(HighlightProperty);
        SetValue(HighlightProperty, inside ? 1.0 : 0.0);
        BeginAnimation(HighlightProperty, Hub.Windows.GlassTheme.Animations
            ? new DoubleAnimation(previous, inside ? 1 : 0, TimeSpan.FromMilliseconds(inside ? 135 : 220))
              { EasingFunction = new QuadraticEase { EasingMode = EasingMode.EaseOut }, FillBehavior = FillBehavior.Stop }
            : null);
    }

    internal void SetBackdrop(GlassBackdrop? backdrop, Rect sample, bool advanced)
    {
        if (_backdrop == backdrop && _sample == sample && _advanced == advanced) return;
        _backdrop = backdrop;
        _sample = sample;
        _advanced = advanced;
        if (!advanced)
        {
            _pointerInside = false;
            BeginAnimation(HighlightProperty, null);
            SetValue(HighlightProperty, 0.0);
        }
        if (backdrop == null) _refraction = null;
        InvalidateBody();
    }

    protected override void OnRender(DrawingContext dc)
    {
        base.OnRender(dc);
        if (RenderSize.Width < 2 || RenderSize.Height < 2) return;
        var bounds = new Rect(RenderSize);
        var radius = Math.Min(CornerRadius, Math.Min(bounds.Width, bounds.Height) / 2);
        if (_body == null || _bodySize != RenderSize)
        {
            _body = new DrawingGroup();
            _bodySize = RenderSize;
            using var body = _body.Open();
            DrawBody(body, bounds, radius);
        }
        dc.DrawDrawing(_body);

        var highlight = (double)GetValue(HighlightProperty) * GlassTheme.Reflections;
        if (!_advanced || highlight <= 0.001) return;
        dc.PushClip(new RectangleGeometry(bounds, radius, radius));
        dc.PushOpacity(highlight);
        var center = new Point(Math.Clamp(_pointer.X, 0, bounds.Width), Math.Clamp(_pointer.Y, 0, bounds.Height));
        dc.DrawRectangle(Spot(Colors.White, 25, center, bounds.Width * 0.48, bounds.Height * 0.76), null, bounds);
        if (_style.Border)
            dc.DrawRoundedRectangle(null,
                new Pen(Spot(Colors.White, 115, center, Math.Clamp(bounds.Width * 0.36, 36, 145),
                    Math.Clamp(bounds.Height * 0.43, 26, 112)), 2.8), bounds, radius, radius);
        dc.Pop();
        dc.Pop();
    }

    private void DrawBody(DrawingContext dc, Rect bounds, double radius)
    {
        for (int i = 5; i >= 1; i--)
        {
            var shadow = bounds;
            shadow.Inflate(i * 2.2, i * 1.5);
            shadow.Offset(0, _style.Shadow ? 6 : 3);
            dc.DrawRoundedRectangle(new SolidColorBrush(Color.FromArgb((byte)Math.Round((_style.Shadow ? 6 : 3) * GlassTheme.Shadows), 5, 6, 12)),
                null, shadow, radius + i, radius + i);
        }

        dc.PushClip(new RectangleGeometry(bounds, radius, radius));
        var backdrop = _advanced ? _backdrop : null;
        if (backdrop != null)
        {
            dc.DrawRectangle(new ImageBrush(backdrop.Frosted)
            {
                Stretch = Stretch.Fill, ViewboxUnits = BrushMappingMode.RelativeToBoundingBox, Viewbox = _sample,
            }, null, bounds);
            if (GlassTheme.Refraction > 0.01)
            {
                var refraction = (_refraction ??= new GlassRefraction()).Render(backdrop.Pixels, _sample, bounds.Size, radius);
                dc.PushOpacity(GlassTheme.Refraction);
                dc.DrawImage(refraction, bounds);
                dc.Pop();
            }
        }

        var tint = TextStyleResolver.ParseColor(_style.Background) ?? Colors.White;
        tint.A = (byte)Math.Round(Math.Clamp(tint.A * Math.Clamp(_style.Opacity, 0, 1) * GlassTheme.Opacity, 0, 255));
        dc.DrawRectangle(new SolidColorBrush(tint), null, bounds);

        // Le fond local peut être clair alors que le bureau autour est assombri.
        var luminance = backdrop?.Pixels.Luminance(_sample) ?? 0;
        var shade = (byte)Math.Round(16 + Math.Clamp((luminance - 0.32) * 112, 0, 65));
        dc.DrawRectangle(new LinearGradientBrush(Color.FromArgb(shade, 12, 14, 24),
            Color.FromArgb((byte)Math.Min(shade + 17, 100), 10, 12, 23), 110), null, bounds);

        // Des traits chevauchants donnent une ombre interne progressive même sans filtre GPU par carte.
        for (int i = 1; i <= 4 && bounds.Width > 14 && bounds.Height > 14; i++)
        {
            var depth = i * 1.65;
            var inset = bounds;
            inset.Inflate(-depth, -depth);
            var innerRadius = Math.Max(0, radius - depth);
            var shadeBrush = new LinearGradientBrush(new GradientStopCollection
            {
                new(Color.FromArgb((byte)((13 - i * 2) * GlassTheme.Shadows), 9, 10, 18), 0), new(Colors.Transparent, 0.27),
                new(Colors.Transparent, 0.60), new(Color.FromArgb((byte)((38 - i * 7) * GlassTheme.Shadows), 8, 10, 18), 1),
            }, new Point(0.10, 0), new Point(0.38, 1));
            dc.DrawRoundedRectangle(null, new Pen(shadeBrush, 4), inset, innerRadius, innerRadius);
        }

        if (_style.Border)
        {
            // Les plages lumineuses décroissent avant de se rejoindre, le contour ne devient jamais un trait continu.
            DrawGlint(dc, bounds, radius, new Point(bounds.Width * 0.13, 0), 0.34, 0.49, 102, 2.5);
            DrawGlint(dc, bounds, radius, new Point(bounds.Width * 0.88, bounds.Height), 0.25, 0.37, 83, 2.2);
            DrawGlint(dc, bounds, radius, new Point(bounds.Width, bounds.Height * 0.17), 0.19, 0.28, 57, 2.0);
        }
        dc.Pop();
    }

    private static void DrawGlint(DrawingContext dc, Rect rect, double radius, Point origin,
        double width, double height, byte opacity, double thickness)
    {
        var light = Spot(Colors.White, (byte)Math.Round(opacity * GlassTheme.Reflections), origin, rect.Width * width, rect.Height * height);
        dc.DrawRoundedRectangle(null, new Pen(light, thickness), rect, radius, radius);
    }

    private static RadialGradientBrush Spot(Color color, byte opacity, Point origin, double width, double height) =>
        new(new GradientStopCollection
        {
            new(Color.FromArgb(opacity, color.R, color.G, color.B), 0),
            new(Color.FromArgb((byte)(opacity * 0.42), color.R, color.G, color.B), 0.46),
            new(Color.FromArgb(0, color.R, color.G, color.B), 1),
        })
        {
            Center = origin, GradientOrigin = origin, RadiusX = width, RadiusY = height,
            MappingMode = BrushMappingMode.Absolute,
        };

    private void InvalidateBody()
    {
        _body = null;
        InvalidateVisual();
    }
}
