using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using Hub.Core;

namespace Hub.Windows;

/// <summary>Fenetre de dialogue minimaliste sombre : sans bordure Windows, coins arrondis, barre de titre avec ✕.</summary>
public class DarkDialog : Window
{
    protected readonly StackPanel Body = new() { Margin = new Thickness(16, 4, 16, 16) };
    protected readonly DockPanel Root = new();

    public DarkDialog(string title, Window owner)
    {
        Title = title;
        Owner = owner;
        Topmost = true;
        WindowStartupLocation = WindowStartupLocation.CenterOwner;
        SizeToContent = SizeToContent.WidthAndHeight;
        ResizeMode = ResizeMode.NoResize;
        ShowInTaskbar = false;
        WindowStyle = WindowStyle.None;
        AllowsTransparency = true; // pour les coins arrondis
        Background = Brushes.Transparent;
        Foreground = Brush("Hub.Text");
        FontFamily = new FontFamily("Segoe UI");
        FontSize = 13;
        MinWidth = 300;

        var close = new Button { Content = Hub.Widgets.Icons.Shape("close", 12, Brush("Hub.Muted")), Padding = new Thickness(7), ToolTip = "Fermer" };
        close.Click += (_, _) => Close();
        var header = new DockPanel { Margin = new Thickness(16, 10, 10, 6), Background = Brushes.Transparent };
        DockPanel.SetDock(close, Dock.Right);
        header.Children.Add(close);
        header.Children.Add(new TextBlock { Text = title, FontWeight = FontWeights.SemiBold, FontSize = 14, VerticalAlignment = VerticalAlignment.Center });
        header.MouseLeftButtonDown += (_, e) => { if (e.ButtonState == System.Windows.Input.MouseButtonState.Pressed) DragMove(); };

        DockPanel.SetDock(header, Dock.Top);
        Root.Children.Add(header);
        Root.Children.Add(Body);
        Content = new Border
        {
            Background = Brush("Hub.Bg"), BorderBrush = Brush("Hub.Border"), BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(12), Child = Root,
        };
        KeyDown += (_, e) => { if (e.Key == System.Windows.Input.Key.Escape) Close(); };
    }

    protected static Brush Brush(string key) => (Brush)(Application.Current?.TryFindResource(key) ?? Brushes.White);

    protected static TextBlock Label(string text) =>
        new() { Text = text, Foreground = Brush("Hub.Muted"), Margin = new Thickness(0, 10, 0, 4) };

    protected Slider AddSlider(string label, double min, double max, double value)
    {
        Body.Children.Add(Label(label));
        var s = new Slider { Minimum = min, Maximum = max, Value = value, Width = 280 };
        Body.Children.Add(s);
        return s;
    }

    /// <summary>« Annuler » et « Enregistrer » en bas a droite.</summary>
    protected void AddButtons(UIElement? container = null)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Margin = new Thickness(0, 16, 0, 0) };
        var cancel = new Button { Content = "Annuler", IsCancel = true, Margin = new Thickness(0, 0, 8, 0) };
        var ok = new Button { Content = "Enregistrer", IsDefault = true, Style = (Style?)Application.Current?.TryFindResource("Hub.PrimaryButton") };
        ok.Click += (_, _) => DialogResult = true;
        row.Children.Add(cancel);
        row.Children.Add(ok);
        Body.Children.Add(row);
    }
}

/// <summary>Liste « ＋ » des widgets a ajouter.</summary>
public sealed class WidgetPicker : DarkDialog
{
    private readonly IReadOnlyList<WidgetType> _types;
    private readonly ListBox _list = new() { Width = 268, MaxHeight = 380 };

    public WidgetPicker(Window owner, IReadOnlyList<WidgetType> types) : base("Ajouter", owner)
    {
        _types = types;
        var search = SearchBox(out var box);
        box.TextChanged += (_, _) => Fill(box.Text);
        box.KeyDown += (_, e) => { if (e.Key == System.Windows.Input.Key.Enter && _list.Items.Count > 0) Pick((WidgetType)((ListBoxItem)_list.Items[0]).Tag); };
        Body.Children.Add(search);
        Body.Children.Add(_list);
        Fill("");
        Loaded += (_, _) => box.Focus();
    }

    public WidgetType? Selected { get; private set; }

    private void Fill(string filter)
    {
        _list.Items.Clear();
        foreach (var t in _types.Where(t => Fold(t.DisplayName).Contains(Fold(filter.Trim()))))
        {
            var row = new StackPanel { Orientation = Orientation.Horizontal };
            row.Children.Add(Hub.Widgets.Icons.Shape(t.Icon, 16, new SolidColorBrush(Color.FromRgb(0xBB, 0xBB, 0xBB))));
            row.Children.Add(new TextBlock { Text = t.DisplayName, Margin = new Thickness(12, 0, 0, 0), VerticalAlignment = VerticalAlignment.Center });
            var item = new ListBoxItem { Content = row, Tag = t };
            item.PreviewMouseLeftButtonUp += (_, _) => Pick(t); // un clic ajoute, sans bouton « OK »
            _list.Items.Add(item);
        }
    }

    private void Pick(WidgetType t)
    {
        Selected = t;
        DialogResult = true;
    }

    /// <summary>Recherche insensible a la casse et aux accents (« meteo » trouve « Météo »).</summary>
    private static string Fold(string s) =>
        new string(s.Normalize(System.Text.NormalizationForm.FormD)
                    .Where(c => System.Globalization.CharUnicodeInfo.GetUnicodeCategory(c) != System.Globalization.UnicodeCategory.NonSpacingMark)
                    .ToArray()).ToLowerInvariant();

    /// <summary>Champ de recherche avec texte d'aide « Rechercher… » quand il est vide.</summary>
    internal static Grid SearchBox(out TextBox box)
    {
        var grid = new Grid { Margin = new Thickness(0, 0, 0, 8) };
        var hint = new TextBlock { Text = "Rechercher…", Foreground = Brush("Hub.Muted"), Margin = new Thickness(10, 0, 0, 0), VerticalAlignment = VerticalAlignment.Center, IsHitTestVisible = false };
        var b = new TextBox();
        b.TextChanged += (_, _) => hint.Visibility = b.Text.Length == 0 ? Visibility.Visible : Visibility.Collapsed;
        grid.Children.Add(b);
        grid.Children.Add(hint);
        box = b;
        return grid;
    }
}

/// <summary>
/// Reglages d'un widget en trois onglets. Carte et Texte s'appliquent en direct sur le vrai widget ;
/// Options a l'enregistrement. Annuler, ✕ ou Echap remettent tout exactement comme avant.
/// </summary>
public sealed class WidgetSettingsDialog : DarkDialog
{
    private static readonly string[] CardColors = { "#FFFFFF", "#000000", "#64B5F6", "#81C784", "#FFD54F", "#E57373", "#BA68C8" };
    private static readonly string[] TextColors = { "#FFFFFF", "#9E9E9E", "#64B5F6", "#81C784", "#FFD54F", "#E57373", "#BA68C8" };
    private readonly WidgetHost _host;
    private readonly WidgetInstance _instance;
    private readonly Hub.Widgets.TextParts? _parts;
    private readonly Action? _materialChanged;
    private string _part = "";
    private Action _reloadText = () => { };

    public WidgetSettingsDialog(Window owner, WidgetHost host, string typeName, Action? materialChanged = null) : base(typeName, owner)
    {
        _host = host;
        _instance = host.Instance;
        _parts = host.Widget.Parts;
        _materialChanged = materialChanged;
        var snapshot = WidgetSnapshot.Take(_instance);

        var tabs = new TabControl { Width = 400, Margin = new Thickness(-16, 0, -16, 0) };
        tabs.Items.Add(new TabItem { Header = "Carte", Content = CardTab() });
        if (_parts is { All.Count: > 0 }) tabs.Items.Add(new TabItem { Header = "Texte", Content = TextTab() });
        if (host.Widget.CreateSettingsView() is { } own) tabs.Items.Add(new TabItem { Header = "Options", Content = own });
        tabs.SelectedIndex = _parts != null ? 1 : 0;
        Body.Children.Add(tabs);
        AddButtons();

        Closed += (_, _) =>
        {
            if (DialogResult == true) return;
            snapshot.Restore(_instance);
            _host.ApplyStyle();
            _parts?.ApplyAll();
        };
    }

    // ---------- Carte ----------

    private UIElement CardTab()
    {
        var s = _instance.Style;
        var panel = new StackPanel();
        panel.Children.Add(Line("Verre liquide", Check(_host.UsesLiquidGlass, v =>
        {
            s.LiquidGlass = v;
            _host.ApplyStyle();
            _materialChanged?.Invoke();
        })));
        panel.Children.Add(Line("Fond", ColorPicker(CardColors, s.Background, hex => { s.Background = hex; _host.ApplyStyle(); })));
        panel.Children.Add(Line("Transparence", Slider(0, 1, s.Opacity, v => { s.Opacity = v; _host.ApplyStyle(); }, v => $"{v * 100:0} %")));
        panel.Children.Add(Line("Coins", Slider(0, 40, s.CornerRadius, v => { s.CornerRadius = v; _host.ApplyStyle(); }, v => $"{v:0} px")));
        panel.Children.Add(Line("Bordure", Check(s.Border, v => { s.Border = v; _host.ApplyStyle(); })));
        panel.Children.Add(Line("Ombre", Check(s.Shadow, v => { s.Shadow = v; _host.ApplyStyle(); })));
        return panel;
    }

    // ---------- Texte ----------

    private UIElement TextTab()
    {
        var parts = _parts!;
        var loading = false; // pendant le pre-remplissage, les controles ne doivent rien ecrire
        var panel = new StackPanel();
        var choose = new ComboBox();
        foreach (var (id, label) in parts.All) choose.Items.Add(new ComboBoxItem { Content = label, Tag = id });
        panel.Children.Add(Line("Partie", choose));
        panel.Children.Add(new Border { Height = 1, Background = Brush("Hub.Border"), Margin = new Thickness(0, 4, 0, 8) });

        var font = new ComboBox();
        var size = new Slider { Minimum = TextStyleResolver.MinSize, Maximum = TextStyleResolver.MaxSize };
        var sizeValue = new TextBlock { Width = 44, TextAlignment = TextAlignment.Right, Foreground = Brush("Hub.Muted"), VerticalAlignment = VerticalAlignment.Center };
        var bold = Toggle("G", FontWeights.Bold, FontStyles.Normal);
        var italic = Toggle("I", FontWeights.Normal, FontStyles.Italic);
        var underline = Toggle("S", FontWeights.Normal, FontStyles.Normal, underline: true);
        var upper = Toggle("AA", FontWeights.Normal, FontStyles.Normal, small: true);
        var colors = new List<(string hex, Border dot)>();
        var colorRow = new WrapPanel();
        var hexBox = new TextBox { Width = 80, Padding = new Thickness(6, 6, 4, 6), Margin = new Thickness(4, 0, 0, 0) };
        foreach (var hex in TextColors) colorRow.Children.Add(Dot(hex, colors, () => Edit(st => st.Color = hex)));
        colorRow.Children.Add(hexBox);
        var opacity = new Slider { Minimum = 0.2, Maximum = 1 };
        var opacityValue = new TextBlock { Width = 44, TextAlignment = TextAlignment.Right, Foreground = Brush("Hub.Muted"), VerticalAlignment = VerticalAlignment.Center };
        var visible = new CheckBox();
        var reset = new Button { Content = "Réinitialiser cette partie", HorizontalAlignment = HorizontalAlignment.Left, Padding = new Thickness(0, 4, 0, 4), Margin = new Thickness(0, 6, 0, 0) };

        var sizeLabel = parts.Relative ? "Taille (relative)" : "Taille";
        panel.Children.Add(Line("Police", font));
        panel.Children.Add(Line(sizeLabel, WithValue(size, sizeValue)));
        var styleRow = new StackPanel { Orientation = Orientation.Horizontal };
        foreach (var t in new[] { bold, italic, underline, upper }) styleRow.Children.Add(t);
        panel.Children.Add(Line("Style", styleRow));
        panel.Children.Add(Line("Couleur", colorRow));
        panel.Children.Add(Line("Opacité", WithValue(opacity, opacityValue)));
        panel.Children.Add(Line("Afficher", visible));
        panel.Children.Add(reset);

        _reloadText = () =>
        {
            loading = true;
            var r = parts.Current(_part);
            var st = _instance.TextStyles.GetValueOrDefault(_part);
            if (font.Items.Count == 0) // polices chargees seulement a l'ouverture de cet onglet
            {
                font.Items.Add(new ComboBoxItem { Content = "(Par défaut)", Tag = "" });
                foreach (var f in Fonts.SystemFontFamilies.Select(f => f.Source).Distinct().OrderBy(n => n, StringComparer.CurrentCultureIgnoreCase))
                    font.Items.Add(new ComboBoxItem { Content = f, Tag = f });
            }
            font.SelectedItem = font.Items.Cast<ComboBoxItem>().FirstOrDefault(i => (string)i.Tag == (st?.Font ?? "")) ?? font.Items[0];
            size.Value = r.Size;
            sizeValue.Text = $"{r.Size:0} px";
            SetOn(bold, r.Weight == FontWeights.Bold);
            SetOn(italic, r.Style == FontStyles.Italic);
            SetOn(underline, r.Underline);
            SetOn(upper, r.Upper);
            var current = $"#{r.Color.R:X2}{r.Color.G:X2}{r.Color.B:X2}";
            foreach (var (hex, dot) in colors) dot.BorderThickness = new Thickness(string.Equals(hex, current, StringComparison.OrdinalIgnoreCase) ? 2 : 0);
            if (!hexBox.IsKeyboardFocusWithin) hexBox.Text = current; // pendant la frappe : ne pas reecrire (le curseur sauterait)
            opacity.Value = r.Opacity;
            opacityValue.Text = $"{r.Opacity * 100:0} %";
            visible.IsChecked = r.Visible;
            loading = false;
        };

        void Edit(Action<TextStyle> change)
        {
            if (loading || _part.Length == 0) return;
            if (!_instance.TextStyles.TryGetValue(_part, out var st)) _instance.TextStyles[_part] = st = new TextStyle();
            change(st);
            parts.ApplyAll();
            _reloadText();
        }

        choose.SelectionChanged += (_, _) => { _part = (string)((ComboBoxItem)choose.SelectedItem).Tag; _reloadText(); };
        font.SelectionChanged += (_, _) => Edit(st => st.Font = font.SelectedItem is ComboBoxItem { Tag: string f } && f.Length > 0 ? f : null);
        size.ValueChanged += (_, _) => Edit(st => st.Size = Math.Round(size.Value));
        bold.Click += (_, _) => Edit(st => st.Bold = IsOn(bold) ? TextStyleResolver.BoldOff(parts.DefaultsOf(_part).Weight) : true);
        italic.Click += (_, _) => Edit(st => st.Italic = !IsOn(italic));
        underline.Click += (_, _) => Edit(st => st.Underline = !IsOn(underline));
        upper.Click += (_, _) => Edit(st => st.Upper = !IsOn(upper));
        hexBox.TextChanged += (_, _) => { if (TextStyleResolver.ParseColor(hexBox.Text) != null) Edit(st => st.Color = hexBox.Text.Trim()); };
        opacity.ValueChanged += (_, _) => Edit(st => st.Opacity = Math.Round(opacity.Value, 2));
        visible.Click += (_, _) => Edit(st => st.Visible = visible.IsChecked == true);
        reset.Click += (_, _) => { _instance.TextStyles.Remove(_part); parts.ApplyAll(); _reloadText(); };

        choose.SelectedIndex = 0;
        return panel;
    }

    // ---------- petits elements ----------

    private static Grid Line(string label, UIElement control)
    {
        var g = new Grid { Margin = new Thickness(0, 0, 0, 10) };
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(110) });
        g.ColumnDefinitions.Add(new ColumnDefinition());
        var l = new TextBlock { Text = label, Foreground = Brush("Hub.Muted"), VerticalAlignment = VerticalAlignment.Center };
        Grid.SetColumn(control, 1);
        g.Children.Add(l);
        g.Children.Add(control);
        return g;
    }

    private static DockPanel WithValue(Slider slider, TextBlock value)
    {
        slider.VerticalAlignment = VerticalAlignment.Center;
        var d = new DockPanel();
        DockPanel.SetDock(value, Dock.Right);
        d.Children.Add(value);
        d.Children.Add(slider);
        return d;
    }

    private static DockPanel Slider(double min, double max, double value, Action<double> changed, Func<double, string> format)
    {
        var s = new Slider { Minimum = min, Maximum = max, Value = Math.Clamp(value, min, max) };
        var v = new TextBlock { Width = 44, TextAlignment = TextAlignment.Right, Foreground = Brush("Hub.Muted"), VerticalAlignment = VerticalAlignment.Center, Text = format(s.Value) };
        s.ValueChanged += (_, _) => { v.Text = format(s.Value); changed(s.Value); };
        return WithValue(s, v);
    }

    private static CheckBox Check(bool value, Action<bool> changed)
    {
        var c = new CheckBox { IsChecked = value };
        c.Click += (_, _) => changed(c.IsChecked == true);
        return c;
    }

    private static WrapPanel ColorPicker(string[] palette, string current, Action<string> picked)
    {
        var row = new WrapPanel();
        var hex = new TextBox { Width = 80, Padding = new Thickness(6, 6, 4, 6), Margin = new Thickness(4, 0, 0, 0), Text = current };
        var dots = new List<(string, Border)>();
        void Mark(string h) { foreach (var (c, d) in dots) d.BorderThickness = new Thickness(string.Equals(c, h, StringComparison.OrdinalIgnoreCase) ? 2 : 0); }
        foreach (var c in palette) row.Children.Add(Dot(c, dots, () => { hex.Text = c; }));
        hex.TextChanged += (_, _) => { if (TextStyleResolver.ParseColor(hex.Text) != null) { picked(hex.Text.Trim()); Mark(hex.Text.Trim()); } };
        row.Children.Add(hex);
        Mark(current);
        return row;
    }

    private static Border Dot(string hex, List<(string, Border)> registry, Action onClick)
    {
        var dot = new Border
        {
            Width = 18, Height = 18, CornerRadius = new CornerRadius(9), Margin = new Thickness(0, 0, 5, 0), Cursor = System.Windows.Input.Cursors.Hand,
            Background = new SolidColorBrush(TextStyleResolver.ParseColor(hex) ?? Colors.White),
            BorderBrush = Brush("Hub.Text"), VerticalAlignment = VerticalAlignment.Center,
        };
        dot.MouseLeftButtonUp += (_, _) => onClick();
        registry.Add((hex, dot));
        return dot;
    }

    private static Button Toggle(string text, FontWeight weight, FontStyle style, bool underline = false, bool small = false)
    {
        var tb = new TextBlock { Text = text, FontWeight = weight, FontStyle = style, FontSize = small ? 11 : 13 };
        if (underline) tb.TextDecorations = TextDecorations.Underline;
        // modele propre : celui du theme assombrit le fond au survol, ce qui rendait illisible un bouton actif
        var border = new FrameworkElementFactory(typeof(Border));
        border.SetBinding(Border.BackgroundProperty, new System.Windows.Data.Binding("Background") { RelativeSource = System.Windows.Data.RelativeSource.TemplatedParent });
        border.SetValue(Border.CornerRadiusProperty, new CornerRadius(6));
        var content = new FrameworkElementFactory(typeof(ContentPresenter));
        content.SetValue(HorizontalAlignmentProperty, HorizontalAlignment.Center);
        content.SetValue(VerticalAlignmentProperty, VerticalAlignment.Center);
        border.AppendChild(content);
        var template = new ControlTemplate(typeof(Button)) { VisualTree = border };
        var hover = new Trigger { Property = IsMouseOverProperty, Value = true };
        hover.Setters.Add(new Setter(OpacityProperty, 0.8));
        template.Triggers.Add(hover);
        return new Button { Content = tb, Width = 32, Height = 28, Margin = new Thickness(0, 0, 4, 0), Template = template };
    }

    private static bool IsOn(Button b) => b.Tag is true;

    private static void SetOn(Button b, bool on)
    {
        b.Tag = on;
        b.Background = on ? Brush("Hub.Text") : Brushes.Transparent;
        b.Foreground = on ? Brush("Hub.OnAccent") : new SolidColorBrush(Color.FromRgb(0x88, 0x88, 0x88));
    }
}

/// <summary>Reglages du hub entier.</summary>
public sealed class HubSettingsDialog : DarkDialog
{
    /// <summary>« Quitter Hub » clique : l'application doit se fermer.</summary>
    public bool QuitRequested { get; private set; }
    /// <summary>Desinstallation confirmee (et si les reglages doivent etre effaces aussi).</summary>
    public bool UninstallRequested { get; private set; }
    public bool DeleteSettingsOnUninstall { get; private set; }

    public HubSettingsDialog(Window owner, HubSettings settings) : base("Réglages du hub", owner)
    {
        // deux colonnes : fond et commandes a gauche, matiere du verre a droite
        var columns = new StackPanel { Orientation = Orientation.Horizontal };
        var left = new StackPanel { Width = 300, Margin = new Thickness(0, 0, 28, 0) };
        var right = new StackPanel { Width = 300 };
        columns.Children.Add(left);
        columns.Children.Add(right);
        Body.Children.Add(columns);

        Slider Add(StackPanel panel, string label, double min, double max, double value)
        {
            panel.Children.Add(Label(label));
            var s = new Slider { Minimum = min, Maximum = max, Value = value, Width = 280 };
            panel.Children.Add(s);
            return s;
        }

        var blur = Add(left, "Intensité du flou", 0, 100, settings.BlurRadius);
        var dim = Add(left, "Assombrissement du fond", 0, 1, settings.Dim);
        var offset = Add(left, "Décalage du bouton (s'il est affiché)", -200, 400, settings.ButtonOffsetX);
        left.Children.Add(Label("Raccourci clavier (ex. Win+Alt+H)"));
        var hotkey = new TextBox { Text = settings.OpenHotkey, Width = 280, HorizontalAlignment = HorizontalAlignment.Left };
        left.Children.Add(hotkey);
        left.Children.Add(Label("Bouton du geste (glisser sur le bureau)"));
        var gesture = new ComboBox { Width = 280, HorizontalAlignment = HorizontalAlignment.Left };
        gesture.Items.Add(new ComboBoxItem { Content = "Clic droit", Tag = "Right" });
        gesture.Items.Add(new ComboBoxItem { Content = "Clic du milieu", Tag = "Middle" });
        gesture.SelectedIndex = settings.GestureButton == "Middle" ? 1 : 0;
        left.Children.Add(gesture);
        var reduce = new CheckBox { Content = "Réduire les animations", IsChecked = settings.ReduceMotion, Margin = new Thickness(0, 16, 0, 0) };
        left.Children.Add(reduce);
        var snap = new CheckBox { Content = "Grille magnétique et guides (mode édition)", IsChecked = settings.Snap, Margin = new Thickness(0, 8, 0, 0) };
        left.Children.Add(snap);
        var showButton = new CheckBox { Content = "Afficher le bouton dans la barre des tâches", IsChecked = settings.ShowTaskbarButton, Margin = new Thickness(0, 8, 0, 0) };
        left.Children.Add(showButton);
        var quit = new Button { Content = "Quitter Hub", HorizontalAlignment = HorizontalAlignment.Left, Margin = new Thickness(0, 16, 0, 0), Padding = new Thickness(12, 4, 12, 4) };
        quit.Click += (_, _) => { QuitRequested = true; DialogResult = false; };
        var uninstall = new Button { Content = "Désinstaller Hub…", Margin = new Thickness(8, 16, 0, 0), Padding = new Thickness(12, 4, 12, 4) };
        uninstall.Click += (_, _) =>
        {
            var confirm = new UninstallDialog(this);
            if (confirm.ShowDialog() != true) return;
            UninstallRequested = true;
            DeleteSettingsOnUninstall = confirm.DeleteSettings;
            DialogResult = false;
        };
        var leave = new StackPanel { Orientation = Orientation.Horizontal };
        leave.Children.Add(quit);
        leave.Children.Add(uninstall);
        left.Children.Add(leave);
        // numero de la version installee : pratique pour verifier qu'une mise a jour est bien passee
        left.Children.Add(new TextBlock
        {
            Text = "Hub " + (typeof(HubSettingsDialog).Assembly.GetName().Version ?? new Version(1, 0, 0)).ToString(3),
            Opacity = 0.5, FontSize = 11, Margin = new Thickness(0, 14, 0, 0),
        });
        var autostart = new CheckBox { Content = "Démarrer avec Windows", IsChecked = Hub.Interop.AutoStart.IsEnabled(), Margin = new Thickness(0, 8, 0, 0) };
        left.Children.Add(autostart);
        var updates = new CheckBox { Content = $"Proposer les mises à jour (version {Hub.Interop.Updater.Current.ToString(3)})", IsChecked = settings.AutoUpdate, Margin = new Thickness(0, 8, 0, 0) };
        left.Children.Add(updates);

        right.Children.Add(Label("Qualité graphique"));
        var quality = new ComboBox { Width = 280, HorizontalAlignment = HorizontalAlignment.Left };
        foreach (var (tag, name) in new[] { ("Economie", "Économie : sans réfraction, plus léger"), ("Equilibre", "Équilibré"), ("Ultra", "Ultra : tous les effets") })
            quality.Items.Add(new ComboBoxItem { Content = name, Tag = tag });
        quality.SelectedIndex = settings.Quality switch { "Economie" => 0, "Ultra" => 2, _ => 1 };
        right.Children.Add(quality);
        var graphics = new CheckBox { Content = "Effets avancés (verre réel, reflets au curseur)", IsChecked = settings.AdvancedGraphics, Margin = new Thickness(0, 10, 0, 0) };
        right.Children.Add(graphics);
        var opacity = Add(right, "Opacité du verre", 0, 1, settings.GlassOpacity);
        var refraction = Add(right, "Réfraction des bords", 0, 1, settings.GlassRefraction);
        var reflections = Add(right, "Reflets", 0, 1, settings.GlassReflections);
        var shadows = Add(right, "Ombres", 0, 1, settings.GlassShadows);
        var radius = Add(right, "Arrondi des coins", 8, 36, settings.GlassCornerRadius);

        // un niveau de qualite regle d'un coup les curseurs concernes ; on peut ensuite les ajuster
        quality.SelectionChanged += (_, _) =>
        {
            var preview = new HubSettings { BlurRadius = blur.Value };
            Hub.Windows.GlassTheme.ApplyQuality(preview, (string)((ComboBoxItem)quality.SelectedItem).Tag);
            graphics.IsChecked = preview.AdvancedGraphics;
            refraction.Value = preview.GlassRefraction;
            reflections.Value = preview.GlassReflections;
            blur.Value = preview.BlurRadius;
        };
        AddButtons();

        Closed += (_, _) =>
        {
            if (DialogResult != true) return;
            settings.BlurRadius = blur.Value;
            settings.Dim = dim.Value;
            settings.ButtonOffsetX = offset.Value;
            settings.OpenHotkey = hotkey.Text.Trim();
            settings.GestureButton = (string)((ComboBoxItem)gesture.SelectedItem).Tag;
            settings.AdvancedGraphics = graphics.IsChecked == true;
            settings.ReduceMotion = reduce.IsChecked == true;
            settings.Snap = snap.IsChecked == true;
            settings.ShowTaskbarButton = showButton.IsChecked == true;
            Hub.Interop.AutoStart.Set(autostart.IsChecked == true);
            settings.AutoUpdate = updates.IsChecked == true;
            settings.Quality = (string)((ComboBoxItem)quality.SelectedItem).Tag;
            settings.GlassOpacity = opacity.Value;
            settings.GlassRefraction = refraction.Value;
            settings.GlassReflections = reflections.Value;
            settings.GlassShadows = shadows.Value;
            settings.GlassCornerRadius = radius.Value;
        };
    }
}

/// <summary>
/// Choix d'un modele d'agencement : l'apercu est calcule avec les vrais widgets, un clic l'applique en direct
/// derriere la fenetre ; « Annuler » remet tout comme avant.
/// </summary>
public sealed class TemplatesDialog : DarkDialog
{
    private readonly List<Border> _cards = new();

    public TemplatesDialog(Window owner, IReadOnlyList<WidgetInstance> widgets, Size screen, Action<LayoutTemplate> apply)
        : base("Modèles d'agencement", owner)
    {
        Body.Children.Add(new TextBlock { Text = "Clique un modèle pour l'essayer : tes widgets et leurs réglages sont gardés.", Foreground = Brush("Hub.Muted"), Margin = new Thickness(0, 0, 0, 10) });
        var grid = new WrapPanel { Width = 3 * 212 };
        foreach (var template in LayoutTemplates.All)
        {
            var card = Card(template, widgets, screen);
            card.MouseLeftButtonUp += (_, _) =>
            {
                foreach (var c in _cards) c.BorderBrush = Brush("Hub.Border");
                card.BorderBrush = new SolidColorBrush(Hub.Widgets.WidgetUi.Accent);
                apply(template);
            };
            _cards.Add(card);
            grid.Children.Add(card);
        }
        Body.Children.Add(grid);
        AddButtons();
    }

    private Border Card(LayoutTemplate template, IReadOnlyList<WidgetInstance> widgets, Size screen)
    {
        const double w = 184, h = w * 9 / 16;
        var preview = new Canvas { Width = w, Height = h, ClipToBounds = true };
        var scale = w / Math.Max(1, screen.Width);
        foreach (var (widget, r) in LayoutTemplates.Arrange(template, widgets, screen))
        {
            var media = widget.Type is "youtube" or "twitch";
            var box = new Border
            {
                Width = Math.Max(2, r.Width * scale), Height = Math.Max(2, r.Height * scale), CornerRadius = new CornerRadius(3),
                Background = new SolidColorBrush(media ? Color.FromArgb(0x99, 0x91, 0x46, 0xFF) : Color.FromArgb(0x38, 0xFF, 0xFF, 0xFF)),
            };
            Canvas.SetLeft(box, r.X * scale);
            Canvas.SetTop(box, r.Y * scale);
            preview.Children.Add(box);
        }
        var stack = new StackPanel();
        stack.Children.Add(new Border { Background = new SolidColorBrush(Color.FromArgb(0x40, 0, 0, 0)), CornerRadius = new CornerRadius(6), Child = preview, Padding = new Thickness(0) });
        stack.Children.Add(new TextBlock { Text = template.Name, FontWeight = FontWeights.SemiBold, Margin = new Thickness(0, 8, 0, 2) });
        stack.Children.Add(new TextBlock { Text = template.Description, Foreground = Brush("Hub.Muted"), FontSize = 11.5, TextWrapping = TextWrapping.Wrap });
        return new Border
        {
            Width = 200, Margin = new Thickness(0, 0, 12, 12), Padding = new Thickness(8), CornerRadius = new CornerRadius(10),
            BorderThickness = new Thickness(1.5), BorderBrush = Brush("Hub.Border"), Background = Brushes.Transparent,
            Cursor = System.Windows.Input.Cursors.Hand, Child = stack, ToolTip = "Essayer ce modèle",
        };
    }
}

/// <summary>Confirmation de la desinstallation : ce qui sera retire, et au choix les reglages.</summary>
public sealed class UninstallDialog : DarkDialog
{
    private readonly CheckBox _settings = new() { Content = "Effacer aussi mes réglages et ma disposition", IsChecked = true, Margin = new Thickness(0, 12, 0, 0) };

    public UninstallDialog(Window owner) : base("Désinstaller Hub", owner)
    {
        Body.Children.Add(new TextBlock
        {
            Width = 360, TextWrapping = TextWrapping.Wrap,
            Text = "Hub va être retiré de ce PC : il ne démarrera plus avec Windows, ses raccourcis et son identifiant de notifications sont effacés" +
                   (Hub.Interop.Uninstaller.DeletesExe ? ", et le fichier Hub.exe est supprimé." : ".") + " Le hub se fermera.",
        });
        Body.Children.Add(_settings);
        var row = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Margin = new Thickness(0, 16, 0, 0) };
        var cancel = new Button { Content = "Annuler", IsCancel = true, Margin = new Thickness(0, 0, 8, 0) };
        var ok = new Button { Content = "Désinstaller", Style = (Style?)Application.Current?.TryFindResource("Hub.PrimaryButton") };
        ok.Click += (_, _) => DialogResult = true;
        row.Children.Add(cancel);
        row.Children.Add(ok);
        Body.Children.Add(row);
    }

    public bool DeleteSettings => _settings.IsChecked == true;
}

/// <summary>Petite fenetre « nouvelle version : mettre a jour ? » ouverte sur le hub ; installe sur « Mettre a jour ».</summary>
public sealed class UpdateDialog : DarkDialog
{
    private readonly TextBlock _status = new() { Width = 340, TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 10, 0, 0), Visibility = Visibility.Collapsed };

    public UpdateDialog(Window owner, UpdateInfo info, Version current) : base("Mise à jour disponible", owner)
    {
        Body.Children.Add(new TextBlock
        {
            Width = 340, TextWrapping = TextWrapping.Wrap, FontSize = 14,
            Text = $"Hub {info.Version.ToString(3)} est disponible (tu as la {current.ToString(3)}). Mettre à jour maintenant ?",
        });
        if (info.Notes.Length > 0)
            Body.Children.Add(new TextBlock
            {
                Width = 340, TextWrapping = TextWrapping.Wrap, Opacity = 0.7, Margin = new Thickness(0, 8, 0, 0),
                Text = info.Notes.Length > 400 ? info.Notes[..400] + "…" : info.Notes,
            });
        Body.Children.Add(_status);
        var row = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Margin = new Thickness(0, 16, 0, 0) };
        var later = new Button { Content = "Non, plus tard", IsCancel = true, Margin = new Thickness(0, 0, 8, 0) };
        var yes = new Button { Content = "Oui, mettre à jour", IsDefault = true, Style = (Style?)Application.Current?.TryFindResource("Hub.PrimaryButton") };
        yes.Click += async (_, _) =>
        {
            yes.IsEnabled = later.IsEnabled = false;
            _status.Text = "Téléchargement de la nouvelle version…";
            _status.Visibility = Visibility.Visible;
            var (ok, error) = await Hub.Interop.Updater.InstallAsync(info);
            if (ok) { Installed = true; DialogResult = true; return; }
            _status.Text = error;
            later.IsEnabled = true;
            later.Content = "Fermer";
        };
        row.Children.Add(later);
        row.Children.Add(yes);
        Body.Children.Add(row);
    }

    /// <summary>Le nouveau hub a ete installe et lance : l'application doit quitter.</summary>
    public bool Installed { get; private set; }
}
