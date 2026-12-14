using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using Hub.Core;
using Geometry = Hub.Core.Geometry;

namespace Hub.Windows;

/// <summary>Cadre d'un widget : carte arrondie, deplacer, redimensionner, menu clic droit.</summary>
public sealed class WidgetHost : Grid
{
    private readonly Border _card = new();
    // contenu reduit avec la carte sur un ecran plus petit que celui du rangement : meme aspect, rien de coupe
    private readonly Decorator _zoom = new();
    private readonly LiquidGlassSurface _glass = new();
    private readonly Grid _presentation = new();
    private readonly Thumb _grip;
    private GlassBackdrop? _backdrop;
    private Size _viewport = ScreenMath.ReferenceSize;
    private bool _advancedGraphics = true;
    private bool _active;
    private bool _editing;          // reglages du widget ouverts
    private bool _layoutEditing;    // mode edition de la disposition
    private readonly Border _outline = new() { IsHitTestVisible = false, BorderThickness = new Thickness(1.5), Opacity = 0 };
    private readonly Button _remove;
    private WidgetShape? _shape;
    private Size _resizeRaw;
    // transformations des animations communes (HubMotion) : zoom, glissement, parallaxe ; la position reelle reste celle du Canvas
    internal readonly ScaleTransform MotionScale = new(1, 1);
    internal readonly TranslateTransform MotionOffset = new();
    internal readonly TranslateTransform ParallaxOffset = new();
    private Point? _dragStart;
    private Point _startPos;

    public WidgetHost(WidgetInstance instance, IWidget widget)
    {
        Instance = instance;
        Widget = widget;

        RenderTransformOrigin = new Point(0.5, 0.5);
        RenderTransform = new TransformGroup { Children = { MotionScale, MotionOffset, ParallaxOffset } };
        _presentation.Children.Add(_glass);
        _zoom.Child = widget.View;
        _card.Child = _zoom;
        _presentation.Children.Add(_card);
        Children.Add(_presentation);

        var grip = _grip = new Thumb { Width = 22, Height = 22, Cursor = Cursors.SizeNWSE, Opacity = 0, IsHitTestVisible = false,
                               HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Bottom,
                               Template = GripTemplate() };
        grip.DragStarted += (_, _) => _resizeRaw = new Size(Width, Height);
        grip.DragDelta += (_, e) =>
        {
            // taille brute suivie a part : le magnetisme ne fait pas deriver la poignee
            _resizeRaw = new Size(Math.Max(Geometry.MinWidgetSizeDip, _resizeRaw.Width + e.HorizontalChange),
                                  Math.Max(Geometry.MinWidgetSizeDip, _resizeRaw.Height + e.VerticalChange));
            var r = SnapRect(new Rect(Canvas.GetLeft(this), Canvas.GetTop(this), _resizeRaw.Width, _resizeRaw.Height), resize: true);
            Width = Math.Max(Geometry.MinWidgetSizeDip, r.Width);
            Height = Math.Max(Geometry.MinWidgetSizeDip, r.Height);
            UpdateGlassPlacement();
        };
        grip.DragCompleted += (_, _) => { UpdateGrip(); Moved?.Invoke(this); };
        Children.Add(_outline);
        Children.Add(grip);
        _remove = new Button
        {
            Width = 24, Height = 24, Margin = new Thickness(-9, -9, 0, 0), HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top,
            ToolTip = "Retirer ce widget", Cursor = Cursors.Hand, Visibility = Visibility.Collapsed, Focusable = false,
            Template = RemoveTemplate(),
        };
        _remove.Click += (_, _) => RemoveRequested?.Invoke(this);
        Children.Add(_remove);
        _zoom.SizeChanged += (_, _) => UpdateShape();
        MouseEnter += (_, e) =>
        {
            if (UsesLiquidGlass && _active) _glass.SetPointer(e.GetPosition(_glass));
            UpdateGrip();
        };
        MouseLeave += (_, _) =>
        {
            _glass.SetPointer(null);
            UpdateGrip();
        };
        PreviewMouseLeftButtonDown += (_, e) =>
        {
            // la carte ne se tasse qu'en mode edition (on la saisit) : sinon le contenu glissait sous la souris et le clic se perdait
            if (_layoutEditing && UsesLiquidGlass && e.OriginalSource is DependencyObject d && FindParent<Thumb>(d) == null)
                GlassMotion.Press(_presentation, true, _active && _advancedGraphics);
        };
        PreviewMouseLeftButtonUp += (_, _) => GlassMotion.Press(_presentation, false, _active && _advancedGraphics);
        LostMouseCapture += (_, _) => GlassMotion.Press(_presentation, false, _active && _advancedGraphics);
        SizeChanged += (_, _) => UpdateGlassPlacement();
        // le verre garde ses couleurs globales : plus de teinte prise sur la pochette ou les miniatures

        var menu = new ContextMenu();
        void Add(string header, Action<WidgetHost>? handler, bool danger = false)
        {
            var item = new MenuItem { Header = header };
            if (danger) item.Style = (Style?)Application.Current?.TryFindResource("Hub.DangerMenuItem");
            item.Click += (_, _) => handler?.Invoke(this);
            menu.Items.Add(item);
        }
        Add("Réglages", h => SettingsRequested?.Invoke(h));
        Add("Dupliquer", h => DuplicateRequested?.Invoke(h));
        Add("Mettre devant", h => FrontRequested?.Invoke(h));
        Add("Retirer", h => RemoveRequested?.Invoke(h), danger: true);
        ContextMenu = menu;

        ApplyStyle();
        SetLayoutEditing(false);
    }

    public WidgetInstance Instance { get; }
    public IWidget Widget { get; }
    public bool UsesLiquidGlass => Instance.Style.LiquidGlass ?? true; // verre liquide par defaut, sauf s'il a ete decoche

    internal void ConfigureGraphics(bool advanced, GlassBackdrop? backdrop, Size viewport, bool active)
    {
        _advancedGraphics = advanced;
        _backdrop = backdrop;
        _viewport = viewport;
        _active = active;
        (Widget as IWidgetVisuals)?.SetAdvancedGraphics(advanced && active);
        if (!active || !advanced)
        {
            _glass.SetPointer(null);
            GlassMotion.Press(_presentation, false, false);
        }
        UpdateGrip();
        UpdateGlassPlacement();
    }

    internal void SetEditing(bool editing)
    {
        _editing = editing;
        UpdateGrip();
    }

    /// <summary>Mode edition : deplacer, redimensionner, retirer. Hors edition, rien ne bouge par megarde.</summary>
    internal void SetLayoutEditing(bool editing)
    {
        _layoutEditing = editing;
        Cursor = editing ? Cursors.SizeAll : null;
        _remove.Visibility = editing ? Visibility.Visible : Visibility.Collapsed;
        ShowOverlap(false);
        GlassMotion.Fade(_outline, editing ? 1 : 0, _advancedGraphics && GlassTheme.Animations);
        UpdateGrip();
    }

    /// <summary>Contour rouge discret quand la carte en recouvre une autre (mode edition).</summary>
    internal void ShowOverlap(bool overlap)
    {
        _outline.BorderBrush = new SolidColorBrush(overlap ? Color.FromArgb(0xC0, 0xFF, 0x5A, 0x5A) : Color.FromArgb(0x59, 0xFF, 0xFF, 0xFF));
        _outline.CornerRadius = _card.CornerRadius;
    }

    /// <summary>Magnetisme fourni par le hub (null = libre). Alt maintenu : placement libre.</summary>
    internal Func<WidgetHost, Rect, bool, Rect>? Snapper { get; set; }

    private Rect SnapRect(Rect r, bool resize) =>
        Snapper != null && (Keyboard.Modifiers & ModifierKeys.Alt) == 0 ? Snapper(this, r, resize) : r;

    private void UpdateShape()
    {
        if (Widget is not IWidgetAdaptive adaptive || _zoom.ActualWidth <= 0 || _zoom.ActualHeight <= 0) return;
        var shape = WidgetShape.Of(_zoom.ActualWidth, _zoom.ActualHeight, _shape);
        if (shape == _shape) return;
        _shape = shape;
        try { adaptive.SetShape(shape); } catch (Exception) { } // un widget en erreur ne casse pas le hub
    }

    private void UpdateGrip()
    {
        var visible = _active && (_editing || _layoutEditing || _grip.IsDragging);
        _grip.IsHitTestVisible = visible;
        GlassMotion.Fade(_grip, visible ? 0.66 : 0, _active && _advancedGraphics);
    }

    internal void UpdateGlassPlacement()
    {
        var left = Canvas.GetLeft(this);
        var top = Canvas.GetTop(this);
        if (!double.IsFinite(left) || !double.IsFinite(top) || !double.IsFinite(Width) || !double.IsFinite(Height) ||
            _viewport.Width <= 0 || _viewport.Height <= 0) return;
        var sample = new Rect(left / _viewport.Width, top / _viewport.Height, Width / _viewport.Width, Height / _viewport.Height);
        _glass.SetBackdrop(_active && _advancedGraphics && UsesLiquidGlass ? _backdrop : null, sample, _active && _advancedGraphics);
    }

    /// <summary>Fin d'un deplacement ou redimensionnement en unites WPF.</summary>
    public event Action<WidgetHost>? Moved;
    public event Action<WidgetHost>? SettingsRequested;
    public event Action<WidgetHost>? RemoveRequested;
    public event Action<WidgetHost>? DuplicateRequested;
    public event Action<WidgetHost>? FrontRequested;

    public void ApplyStyle()
    {
        var s = Instance.Style;
        _glass.Visibility = UsesLiquidGlass ? Visibility.Visible : Visibility.Collapsed;
        if (UsesLiquidGlass)
        {
            _glass.ApplyStyle(s);
            _card.Background = Brushes.Transparent;
            _card.BorderThickness = new Thickness(0);
            _card.Effect = null;
            _card.CornerRadius = new CornerRadius(_glass.CornerRadius);
            _card.Padding = Instance.Type == "music" ? new Thickness(19, 13, 19, 10) : new Thickness(16);
            UpdateGlassPlacement();
            return;
        }
        // couleur en cours de saisie (ex. « #3F ») : on garde blanc plutot que de planter
        var color = TextStyleResolver.ParseColor(s.Background) ?? Colors.White;
        _card.Background = new SolidColorBrush(color) { Opacity = Math.Clamp(s.Opacity, 0, 1) };
        _card.BorderBrush = new SolidColorBrush(Color.FromArgb(0x1F, 0xFF, 0xFF, 0xFF));
        _card.BorderThickness = new Thickness(s.Border ? 1 : 0);
        _card.CornerRadius = new CornerRadius(Math.Max(0, s.CornerRadius));
        _card.Padding = new Thickness(12);
        _card.Effect = s.Shadow ? new System.Windows.Media.Effects.DropShadowEffect { BlurRadius = 24, ShadowDepth = 6, Opacity = 0.45 } : null;
        UpdateGlassPlacement();
    }

    public void SetContentScale(double scale)
    {
        var current = (_zoom.LayoutTransform as ScaleTransform)?.ScaleX ?? 1;
        if (Math.Abs(current - scale) < 0.001) return;
        _zoom.LayoutTransform = scale < 1 ? new ScaleTransform(scale, scale) : Transform.Identity;
    }

    protected override void OnMouseLeftButtonDown(MouseButtonEventArgs e)
    {
        base.OnMouseLeftButtonDown(e);
        e.Handled = true; // un clic sur un widget ne ferme pas le hub
        if (!_layoutEditing) return;
        if (e.OriginalSource is DependencyObject d && (FindParent<Thumb>(d) != null || FindParent<Button>(d) != null)) return;
        _dragStart = e.GetPosition((IInputElement)Parent);
        _startPos = new Point(Canvas.GetLeft(this), Canvas.GetTop(this));
        CaptureMouse();
    }

    protected override void OnMouseMove(MouseEventArgs e)
    {
        base.OnMouseMove(e);
        if (UsesLiquidGlass && _active) _glass.SetPointer(e.GetPosition(_glass));
        if (_dragStart is not { } start) return;
        var p = e.GetPosition((IInputElement)Parent);
        var r = SnapRect(new Rect(_startPos.X + p.X - start.X, _startPos.Y + p.Y - start.Y, Width, Height), resize: false);
        Canvas.SetLeft(this, r.X);
        Canvas.SetTop(this, r.Y);
        UpdateGlassPlacement();
    }

    protected override void OnMouseLeftButtonUp(MouseButtonEventArgs e)
    {
        base.OnMouseLeftButtonUp(e);
        if (_dragStart == null) return;
        _dragStart = null;
        ReleaseMouseCapture();
        Moved?.Invoke(this);
    }

    protected override void OnLostMouseCapture(MouseEventArgs e)
    {
        base.OnLostMouseCapture(e);
        if (e.OriginalSource != this || _dragStart == null) return;
        _dragStart = null;
        Moved?.Invoke(this);
    }

    private static T? FindParent<T>(DependencyObject d) where T : DependencyObject
    {
        for (var cur = d; cur != null; cur = VisualTreeHelper.GetParent(cur))
            if (cur is T t) return t;
        return null;
    }

    private static ControlTemplate RemoveTemplate()
    {
        var circle = new FrameworkElementFactory(typeof(Border));
        circle.SetValue(Border.BackgroundProperty, new SolidColorBrush(Color.FromArgb(0xE6, 0x2A, 0x2A, 0x32)));
        circle.SetValue(Border.BorderBrushProperty, new SolidColorBrush(Color.FromArgb(0x55, 0xFF, 0xFF, 0xFF)));
        circle.SetValue(Border.BorderThicknessProperty, new Thickness(1));
        circle.SetValue(Border.CornerRadiusProperty, new CornerRadius(12));
        var cross = new FrameworkElementFactory(typeof(System.Windows.Shapes.Path));
        cross.SetValue(System.Windows.Shapes.Path.DataProperty, System.Windows.Media.Geometry.Parse("M8,8 L16,16 M16,8 L8,16"));
        cross.SetValue(System.Windows.Shapes.Shape.StrokeProperty, Brushes.White);
        cross.SetValue(System.Windows.Shapes.Shape.StrokeThicknessProperty, 1.6);
        circle.AppendChild(cross);
        return new ControlTemplate(typeof(Button)) { VisualTree = circle };
    }

    private static ControlTemplate GripTemplate()
    {
        // petit coin en pointilles, en bas a droite
        var path = new FrameworkElementFactory(typeof(System.Windows.Shapes.Path));
        path.SetValue(System.Windows.Shapes.Path.DataProperty, System.Windows.Media.Geometry.Parse("M14,4 L4,14 M14,9 L9,14"));
        path.SetValue(System.Windows.Shapes.Shape.StrokeProperty, Brushes.White);
        path.SetValue(System.Windows.Shapes.Shape.StrokeThicknessProperty, 1.5);
        var root = new FrameworkElementFactory(typeof(Border));
        root.SetValue(Border.BackgroundProperty, Brushes.Transparent);
        root.AppendChild(path);
        return new ControlTemplate(typeof(Thumb)) { VisualTree = root };
    }
}
