using System.ComponentModel;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Effects;
using System.Windows.Media.Imaging;
using System.Windows.Shapes;
using System.Windows.Threading;
using Hub.Core;
using Hub.Interop;
using Geometry = Hub.Core.Geometry;

namespace Hub.Windows;

/// <summary>Hub plein ecran : capture floutee en fond, widgets par-dessus. Gardee en memoire, cachee quand fermee.</summary>
public sealed class HubWindow : Window
{
    private readonly LayoutStore _store;
    private readonly WidgetRegistry _registry;
    private readonly HubLayout _layout;
    private readonly Image _background = new() { Stretch = Stretch.Fill };
    private readonly BlurEffect _blur = new() { RenderingBias = RenderingBias.Performance };
    private readonly Rectangle _dim = new() { Fill = Brushes.Black };
    private readonly Canvas _canvas = new() { Background = Brushes.Transparent };
    private readonly Button _close;
    private readonly List<WidgetHost> _hosts = new();
    private readonly Grid _stage = new();
    // mode edition : lignes guides du magnetisme, barre d'outils, historique annuler / retablir
    private readonly Canvas _guides = new() { IsHitTestVisible = false };
    private readonly Border _editBar = new();
    private Button _undoButton = null!, _redoButton = null!;
    private LayoutHistory _history = null!;
    private bool _editMode;
    private Rect _monitor;
    private volatile bool _isOpen;
    private bool _quitting;
    private GlassBackdrop? _glassBackdrop;

    public HubWindow(LayoutStore store, WidgetRegistry registry)
    {
        _store = store;
        _registry = registry;
        _layout = store.Load();

        WindowStyle = WindowStyle.None;
        ResizeMode = ResizeMode.NoResize;
        Topmost = true;
        ShowInTaskbar = false;
        Background = Brushes.Black;
        Foreground = Brushes.White;
        UseLayoutRounding = true;
        SnapsToDevicePixels = true;

        _background.Effect = _blur;
        var root = new Grid();
        root.Children.Add(_background);
        root.Children.Add(_dim);
        // La scene occupe directement les dimensions WPF du moniteur.
        _stage.Children.Add(_canvas);
        _stage.Children.Add(_guides);
        root.Children.Add(_stage);

        var tools = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right,
                                     VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, 16, 16, 0) };
        tools.Children.Add(RoundButton("move", "Modifier la disposition (E)", () => SetEditMode(!_editMode)));
        tools.Children.Add(RoundButton("plus", "Ajouter un widget", AddWidget));
        tools.Children.Add(RoundButton("layout", "Modèles d'agencement", OpenTemplates));
        tools.Children.Add(RoundButton("gear", "Réglages du hub", OpenHubSettings));
        tools.Children.Add(RoundButton("close", "Fermer le hub", CloseHub)); // aussi sur l'ecran sans le carre bleu
        _stage.Children.Add(tools);
        BuildEditBar();
        _stage.Children.Add(_editBar);

        // le hub recouvre la barre : on redessine un bouton de fermeture a l'endroit du bouton du hub
        _close = RoundButton("close", "Fermer le hub", CloseHub);
        _close.HorizontalAlignment = HorizontalAlignment.Left;
        _close.VerticalAlignment = VerticalAlignment.Top;
        _close.Visibility = Visibility.Collapsed;
        _stage.Children.Add(_close);
        Content = root;
        // Laisse WPF appliquer le nouveau DPI avant de remettre la fenetre aux dimensions physiques de l'ecran.
        DpiChanged += (_, _) => Dispatcher.BeginInvoke(() =>
        {
            if (!IsVisible) return;
            Native.SetWindowRectPx(this, _monitor);
            RefreshGlassBackdrop(IsOpen);
            PlaceCloseButton();
        }, DispatcherPriority.Loaded);

        _canvas.MouseLeftButtonDown += (_, e) => { if (e.OriginalSource == _canvas) CloseHub(); };
        _canvas.SizeChanged += (_, _) => LayoutAll();
        KeyDown += OnKey;
        MouseMove += (_, e) =>
        {
            // parallaxe tres legere : seulement hub ouvert, hors edition, effets avances et animations permises
            if (!IsOpen || _editMode || !GlassTheme.Animations || !Settings.AdvancedGraphics) return;
            var offset = MotionMath.Parallax(e.GetPosition(_canvas), ScreenSize);
            foreach (var h in _hosts) HubMotion.SetParallax(h, offset);
        };

        foreach (var instance in _layout.Widgets) AddHost(instance);
        _history = new LayoutHistory(LayoutSnapshot.Capture(_layout.Widgets));
        ApplySettings();
    }

    public bool IsOpen => _isOpen;
    public HubSettings Settings => _layout.Settings;
    public event Action? OpenedChanged;
    public event Action? SettingsChanged;

    public void Open()
    {
        if (IsOpen) return;
        CancelGesturePreview();
        // l'ecran ou se trouve la souris, en pixels reels (resolution et zoom ont pu changer depuis le lancement)
        OpenOnMonitor(Native.MonitorAtCursor(), animate: true);
    }

    internal void PreviewGesture(Point origin, double progress)
    {
        if (IsOpen) return;
        if (progress <= 0 || (Settings.BlurRadius <= 0 && Settings.Dim <= 0))
        {
            if (IsVisible) Hide();
            return;
        }

        if (_background.Source == null)
        {
            _monitor = Native.MonitorAt(origin);
            _background.Source = Native.CaptureScreen(_monitor);
        }

        ApplyBackground(progress);
        if (IsVisible) return;
        _stage.Visibility = Visibility.Hidden;
        ShowActivated = false;
        ShowOnMonitor();
    }

    internal void CancelGesturePreview()
    {
        if (IsOpen || _background.Source == null) return;
        Hide();
        _background.Source = null;
        _stage.Visibility = Visibility.Visible;
        ShowActivated = true;
    }

    internal void OpenFromGesture(Point origin)
    {
        if (IsOpen) return;
        // Garde le meme ecran et la meme capture quand le geste a deja affiche le fond.
        OpenOnMonitor(_background.Source == null ? Native.MonitorAt(origin) : _monitor, animate: false);
    }

    private void OpenOnMonitor(Rect monitor, bool animate)
    {
        _monitor = monitor;
        _background.Source ??= Native.CaptureScreen(_monitor); // capture avant d'afficher la fenetre
        ApplySettings();
        if (animate) AnimateOpeningBackground();
        _stage.Visibility = Visibility.Visible;
        ShowActivated = true;
        if (!IsVisible) ShowOnMonitor();
        RefreshGlassBackdrop(true);
        PlaceCloseButton();
        Activate();
        Focus();
        foreach (var h in _hosts) { try { h.Widget.Resume(); } catch (Exception) { } }
        if (animate)
        {
            // les cartes arrivent l'une apres l'autre, dans l'ordre de lecture (moins de 0,3 s en tout)
            var delays = MotionMath.Stagger(_hosts.Select(HostRect).ToList());
            for (var i = 0; i < _hosts.Count; i++) HubMotion.Appear(_hosts[i], delays[i]);
        }
        _isOpen = true;
        OpenedChanged?.Invoke();
    }

    private void ShowOnMonitor()
    {
        Native.SetWindowRectPx(this, _monitor);
        Show();
        Native.SetWindowRectPx(this, _monitor);
    }

    public void CloseHub()
    {
        if (!IsOpen)
        {
            CancelGesturePreview();
            return;
        }
        SetEditMode(false);
        foreach (var h in _hosts) HubMotion.SetParallax(h, new Vector());
        // un widget en erreur ne doit jamais empecher le hub de se fermer
        foreach (var h in _hosts) { try { h.Widget.Pause(); } catch (Exception) { } }
        RefreshGlassBackdrop(false);
        Hide();
        StopOpeningAnimation();
        _background.Source = null; // libere la capture (~5 Mo)
        _isOpen = false;
        OpenedChanged?.Invoke();
    }

    public void Toggle() { if (IsOpen) CloseHub(); else Open(); }

    /// <summary>Rectangle du carre bleu en pixels physiques (fourni par le bouton de la barre).</summary>
    public Func<Rect?>? TaskbarButtonRect { get; set; }

    // ✕ redessine a l'endroit du carre bleu, si celui-ci est sur l'ecran ou s'ouvre le hub
    private void PlaceCloseButton()
    {
        var r = TaskbarButtonRect?.Invoke() is { } px ? ScreenMath.ToLogical(px, _monitor, VisualTreeHelper.GetDpi(this)) : null;
        _close.Visibility = r == null ? Visibility.Collapsed : Visibility.Visible;
        if (r is { } l) _close.Margin = new Thickness(l.X + (l.Width - _close.Width) / 2, l.Y + (l.Height - _close.Height) / 2, 0, 0);
    }

    public void Quit() { _quitting = true; Close(); }

    protected override void OnClosing(CancelEventArgs e)
    {
        base.OnClosing(e);
        if (_quitting) return;
        e.Cancel = true; // Alt+F4 ferme le hub, pas l'application
        CloseHub();
    }

    private void AddHost(WidgetInstance instance)
    {
        var widget = _registry.Create(instance);
        if (widget == null) return; // type inconnu : ignore a l'affichage, garde dans le fichier
        var host = new WidgetHost(instance, widget);
        host.Moved += OnMoved;
        host.SettingsRequested += OpenWidgetSettings;
        host.RemoveRequested += RemoveWidget;
        host.DuplicateRequested += DuplicateWidget;
        host.FrontRequested += BringToFront;
        host.Snapper = SnapHost;
        host.SetLayoutEditing(_editMode);
        if (widget is IWidgetChanged changed) changed.Changed += Save;
        _hosts.Add(host);
        _canvas.Children.Add(host);
        Place(host);
        UpdateZOrder();
        if (IsOpen) widget.Resume();
        if (IsOpen) RefreshGlassBackdrop(true);
        if (IsOpen) HubMotion.Appear(host, 0); // nouveau widget, dupliquer, annuler un retrait
        if (_editMode) HubMotion.EditScale(host, true);
    }

    // l'ordre de la liste sauvegardee est l'ordre d'empilement : le dernier est devant
    private void UpdateZOrder()
    {
        foreach (var h in _hosts) Panel.SetZIndex(h, _layout.Widgets.IndexOf(h.Instance));
    }

    private void DuplicateWidget(WidgetHost host)
    {
        AddHost(LayoutOps.Duplicate(_layout, host.Instance));
        Commit();
    }

    private void BringToFront(WidgetHost host)
    {
        LayoutOps.BringToFront(_layout, host.Instance);
        UpdateZOrder();
        Save();
    }

    private Size ScreenSize => _canvas.ActualWidth > 0 && _canvas.ActualHeight > 0
        ? new Size(_canvas.ActualWidth, _canvas.ActualHeight)
        : ScreenMath.ReferenceSize;

    private void Place(WidgetHost host)
    {
        Geometry.Clamp(host.Instance);
        var r = Geometry.ToViewport(host.Instance, ScreenSize);
        Canvas.SetLeft(host, r.X);
        Canvas.SetTop(host, r.Y);
        host.Width = r.Width;
        host.Height = r.Height;
        host.SetContentScale(Geometry.ContentScale(host.Instance, ScreenSize));
        host.ConfigureGraphics(Settings.AdvancedGraphics, _glassBackdrop, ScreenSize, IsOpen);
    }

    private void LayoutAll() { foreach (var h in _hosts) Place(h); }

    /// <summary>Comme LayoutAll, mais chaque carte glisse depuis son ancienne place (annuler, modele).</summary>
    private void LayoutAllGliding()
    {
        var before = _hosts.ToDictionary(h => h, h => new Point(Canvas.GetLeft(h), Canvas.GetTop(h)));
        LayoutAll();
        foreach (var h in _hosts)
            if (before.TryGetValue(h, out var old) && double.IsFinite(old.X) && double.IsFinite(old.Y))
                HubMotion.GlideFrom(h, old, new Point(Canvas.GetLeft(h), Canvas.GetTop(h)));
    }

    private void OnMoved(WidgetHost host)
    {
        var px = new Rect(Canvas.GetLeft(host), Canvas.GetTop(host), host.Width, host.Height);
        Geometry.FromViewport(host.Instance, px, ScreenSize);
        Place(host); // ramene dans l'ecran si glisse en partie dehors
        _guides.Children.Clear();
        UpdateOverlaps();
        Commit();
    }

    private void AddWidget()
    {
        var picker = new WidgetPicker(this, _registry.All);
        if (picker.ShowDialog() != true || picker.Selected is not { } type) return;
        var instance = new WidgetInstance
        {
            Type = type.Id, W = type.DefaultW, H = type.DefaultH,
            X = (1 - type.DefaultW) / 2, Y = (1 - type.DefaultH) / 2,
        };
        _layout.Widgets.Add(instance);
        AddHost(instance);
        Commit();
    }

    private void RemoveWidget(WidgetHost host)
    {
        _layout.Widgets.Remove(host.Instance);
        RemoveHost(host, keepVisual: true); // le widget s'arrete tout de suite (ex. un minuteur ne sonnera plus)
        UpdateOverlaps();
        Commit(); // Ctrl+Z le remet
        HubMotion.Disappear(host, () => _canvas.Children.Remove(host)); // seule l'image de la carte s'efface avant de partir
    }

    private void RemoveHost(WidgetHost host, bool keepVisual = false)
    {
        try { host.Widget.Pause(); (host.Widget as IDisposable)?.Dispose(); } catch (Exception) { } // ex. minuteur retire : il ne doit plus sonner
        _hosts.Remove(host);
        if (!keepVisual) _canvas.Children.Remove(host);
    }

    // ---------- mode edition ----------

    private void SetEditMode(bool on)
    {
        if (_editMode == on) return;
        _editMode = on;
        foreach (var h in _hosts)
        {
            h.SetLayoutEditing(on);
            HubMotion.EditScale(h, on);
            if (on) HubMotion.SetParallax(h, new Vector()); // en edition, rien ne bouge tout seul
        }
        _guides.Children.Clear();
        _editBar.IsHitTestVisible = on;
        GlassMotion.Fade(_editBar, on ? 1 : 0, GlassTheme.Animations);
        if (on) UpdateOverlaps();
        UpdateHistoryButtons();
    }

    private void OnKey(object sender, KeyEventArgs e)
    {
        var typing = Keyboard.FocusedElement is TextBox or PasswordBox;
        var ctrl = (Keyboard.Modifiers & ModifierKeys.Control) != 0;
        if (e.Key == Key.Escape) { if (_editMode) SetEditMode(false); else CloseHub(); e.Handled = true; }
        else if (typing) return;
        else if (e.Key == Key.E && !ctrl) { SetEditMode(!_editMode); e.Handled = true; }
        else if (ctrl && e.Key == Key.Z && (Keyboard.Modifiers & ModifierKeys.Shift) != 0) { Redo(); e.Handled = true; }
        else if (ctrl && e.Key == Key.Z) { Undo(); e.Handled = true; }
        else if (ctrl && e.Key == Key.Y) { Redo(); e.Handled = true; }
    }

    private void BuildEditBar()
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal };
        row.Children.Add(new TextBlock
        {
            Text = "Mode édition · glisse pour déplacer, coin pour redimensionner, Alt pour placer librement",
            Foreground = Brushes.White, Opacity = 0.85, FontSize = 13, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(4, 0, 14, 0),
        });
        Button Pill(string text, Action click, bool primary = false)
        {
            var b = new Button { Content = text, Margin = new Thickness(4, 0, 0, 0), Padding = new Thickness(12, 5, 12, 5), Cursor = Cursors.Hand };
            if (primary) b.Style = (Style?)Application.Current?.TryFindResource("Hub.PrimaryButton");
            b.Click += (_, _) => click();
            return b;
        }
        _undoButton = Pill("Annuler", Undo);
        _undoButton.ToolTip = "Ctrl+Z";
        _redoButton = Pill("Rétablir", Redo);
        _redoButton.ToolTip = "Ctrl+Y";
        row.Children.Add(_undoButton);
        row.Children.Add(_redoButton);
        row.Children.Add(Pill("Terminer", () => SetEditMode(false), primary: true));
        _editBar.Child = row;
        _editBar.Background = new SolidColorBrush(Color.FromArgb(0xE0, 0x1E, 0x1D, 0x25));
        _editBar.BorderBrush = new SolidColorBrush(Color.FromArgb(0x30, 0xFF, 0xFF, 0xFF));
        _editBar.BorderThickness = new Thickness(1);
        _editBar.CornerRadius = new CornerRadius(14);
        _editBar.Padding = new Thickness(10, 6, 6, 6);
        _editBar.HorizontalAlignment = HorizontalAlignment.Center;
        _editBar.VerticalAlignment = VerticalAlignment.Top;
        _editBar.Margin = new Thickness(0, 16, 0, 0);
        _editBar.Opacity = 0;
        _editBar.IsHitTestVisible = false;
    }

    private Rect HostRect(WidgetHost h) => new(Canvas.GetLeft(h), Canvas.GetTop(h), h.Width, h.Height);

    /// <summary>Magnetisme entre cartes et lignes guides pendant un deplacement ou un redimensionnement.</summary>
    private Rect SnapHost(WidgetHost host, Rect proposed, bool resize)
    {
        _guides.Children.Clear();
        if (!Settings.Snap) return proposed;
        var result = Snapping.Snap(proposed, _hosts.Where(h => h != host).Select(HostRect), ScreenSize, resize, GlassTheme.WidgetGap, GlassTheme.WidgetGap);
        var brush = new SolidColorBrush(Color.FromArgb(0xB0, 0x7F, 0xB2, 0xFF));
        foreach (var x in result.VerticalGuides)
            _guides.Children.Add(new System.Windows.Shapes.Line { X1 = x, X2 = x, Y1 = 0, Y2 = ScreenSize.Height, Stroke = brush, StrokeThickness = 1, StrokeDashArray = new DoubleCollection { 4, 4 } });
        foreach (var y in result.HorizontalGuides)
            _guides.Children.Add(new System.Windows.Shapes.Line { X1 = 0, X2 = ScreenSize.Width, Y1 = y, Y2 = y, Stroke = brush, StrokeThickness = 1, StrokeDashArray = new DoubleCollection { 4, 4 } });
        return result.Rect;
    }

    private void UpdateOverlaps()
    {
        if (!_editMode) return;
        foreach (var h in _hosts)
            h.ShowOverlap(_hosts.Any(o => o != h && Snapping.Overlaps(HostRect(h), HostRect(o))));
    }

    private void Commit()
    {
        _history.Commit(LayoutSnapshot.Capture(_layout.Widgets));
        UpdateHistoryButtons();
        Save();
    }

    private void Undo() => ApplySnapshot(_history.Undo());
    private void Redo() => ApplySnapshot(_history.Redo());

    private void ApplySnapshot(LayoutSnapshot? snap)
    {
        if (snap == null) return;
        var (toAdd, toRemove) = LayoutHistory.Restore(snap, _layout.Widgets);
        foreach (var w in toRemove)
        {
            if (_hosts.FirstOrDefault(h => h.Instance == w) is { } host) RemoveHost(host);
            _layout.Widgets.Remove(w);
        }
        // meme ordre que dans l'etat restaure (ordre d'empilement)
        var order = snap.Items.Select(i => i.Widget).ToList();
        foreach (var w in toAdd) _layout.Widgets.Add(w);
        _layout.Widgets.Sort((a, b) => order.IndexOf(a).CompareTo(order.IndexOf(b)));
        foreach (var w in toAdd) AddHost(w);
        LayoutAllGliding();
        UpdateZOrder();
        UpdateOverlaps();
        UpdateHistoryButtons();
        Save();
    }

    private void UpdateHistoryButtons()
    {
        if (_undoButton == null) return;
        _undoButton.IsEnabled = _history?.CanUndo == true;
        _redoButton.IsEnabled = _history?.CanRedo == true;
    }

    private void OpenWidgetSettings(WidgetHost host)
    {
        var name = _registry.All.FirstOrDefault(t => t.Id == host.Instance.Type)?.DisplayName ?? "Widget";
        // Carte et Texte sont deja appliques en direct (et remis comme avant si on annule)
        bool saved;
        host.SetEditing(true);
        try
        {
            saved = new WidgetSettingsDialog(this, host, name, () => RefreshGlassBackdrop(IsOpen)).ShowDialog() == true;
        }
        finally
        {
            host.SetEditing(false);
            RefreshGlassBackdrop(IsOpen);
        }
        if (!saved) return;
        host.Widget.ApplyOptions();
        Save();
    }

    private void OpenTemplates()
    {
        var before = _layout.Widgets.Select(w => (w, w.Placement, w.X, w.Y, w.W, w.H)).ToList();
        var dialog = new TemplatesDialog(this, _layout.Widgets, ScreenSize, template =>
        {
            foreach (var (w, r) in LayoutTemplates.Arrange(template, _layout.Widgets, ScreenSize)) Geometry.Assign(w, r, ScreenSize);
            LayoutAllGliding();
        });
        if (dialog.ShowDialog() == true) { Commit(); return; }
        foreach (var (w, placement, x, y, width, height) in before) { w.Placement = placement; w.X = x; w.Y = y; w.W = width; w.H = height; }
        LayoutAllGliding();
    }

    /// <summary>Enregistre la disposition et les reglages (ex. apres le premier lancement).</summary>
    public void SaveSettings() => Save();

    public void OpenHubSettings()
    {
        var dialog = new HubSettingsDialog(this, _layout.Settings);
        var saved = dialog.ShowDialog() == true;
        if (dialog.QuitRequested) { Quit(); Application.Current.Shutdown(); return; }
        if (!saved) return;
        ApplySettings();
        Save();
        SettingsChanged?.Invoke();
    }

    private void ApplySettings()
    {
        GlassTheme.Apply(Settings);
        FontFamily = GlassTheme.Font;
        foreach (var h in _hosts) h.ApplyStyle(); // nouveaux reglages du verre sur toutes les cartes
        StopOpeningAnimation();
        ApplyBackground(1);
        RefreshGlassBackdrop(IsOpen);
    }

    private void RefreshGlassBackdrop(bool active)
    {
        var source = _background.Source as BitmapSource;
        var dpi = VisualTreeHelper.GetDpi(this);
        if (!active || !Settings.AdvancedGraphics || source == null || !_hosts.Any(h => h.UsesLiquidGlass))
            _glassBackdrop = null;
        else if (_glassBackdrop == null || _glassBackdrop.Source != source || !_glassBackdrop.Dpi.Equals(dpi))
        {
            try { _glassBackdrop = GlassBackdrop.Create(source, dpi); }
            catch (Exception e) when (e is InvalidOperationException or OutOfMemoryException or System.Runtime.InteropServices.COMException)
            {
                _glassBackdrop = null;
            }
        }
        foreach (var host in _hosts)
            host.ConfigureGraphics(Settings.AdvancedGraphics, _glassBackdrop, ScreenSize, active);
    }

    private void ApplyBackground(double progress)
    {
        _blur.Radius = Math.Clamp(Settings.BlurRadius, 0, 100) * progress;
        _dim.Opacity = Math.Clamp(Settings.Dim, 0, 1) * progress;
    }

    private void AnimateOpeningBackground()
    {
        if (!Hub.Windows.GlassTheme.Animations) return;

        var duration = TimeSpan.FromMilliseconds(240);
        var easing = new QuadraticEase { EasingMode = EasingMode.EaseOut };
        DoubleAnimation FromClear(double target) => new(0, target, duration)
        {
            EasingFunction = easing,
            FillBehavior = FillBehavior.Stop,
        };

        if (_blur.Radius > 0)
            _blur.BeginAnimation(BlurEffect.RadiusProperty, FromClear(_blur.Radius));
        if (_dim.Opacity > 0)
            _dim.BeginAnimation(OpacityProperty, FromClear(_dim.Opacity));
    }

    private void StopOpeningAnimation()
    {
        _blur.BeginAnimation(BlurEffect.RadiusProperty, null);
        _dim.BeginAnimation(OpacityProperty, null);
    }

    private void Save() => _store.TrySave(_layout); // echec (disque plein, fichier verrouille) : la disposition reste en memoire

    private static Button RoundButton(string icon, string tooltip, Action onClick)
    {
        var b = new Button
        {
            Content = Hub.Widgets.Icons.Shape(icon, 16), ToolTip = tooltip, Width = 40, Height = 40, Margin = new Thickness(6, 0, 0, 0),
            FontSize = 18, Foreground = Brushes.White, Cursor = Cursors.Hand,
            Template = RoundTemplate(),
        };
        b.Click += (_, _) => onClick();
        return b;
    }

    private static ControlTemplate RoundTemplate()
    {
        var border = new FrameworkElementFactory(typeof(Border));
        border.SetValue(Border.BackgroundProperty, new SolidColorBrush(Color.FromArgb(0x33, 0xFF, 0xFF, 0xFF)));
        border.SetValue(Border.CornerRadiusProperty, new CornerRadius(20));
        var content = new FrameworkElementFactory(typeof(ContentPresenter));
        content.SetValue(HorizontalAlignmentProperty, HorizontalAlignment.Center);
        content.SetValue(VerticalAlignmentProperty, VerticalAlignment.Center);
        border.AppendChild(content);
        return new ControlTemplate(typeof(Button)) { VisualTree = border };
    }
}
