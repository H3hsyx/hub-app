using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Documents;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using Hub.Core;
using Hub.Tests.Personnalisation;
using Hub.Windows;

namespace Hub.Tests;

/// <summary>
/// Images de reference de la version C# pour la migration Rust (parite visuelle) : rendues hors ecran,
/// sur un fond synthetique (aucune donnee personnelle), toujours identiques. Le moteur Rust rend les memes scenes
/// et les compare pixel par pixel (crates/hub-render). Regenerer : HUB_WRITE_REFERENCE=1 dotnet test --filter RenderReference
/// </summary>
public class RenderReferenceTests
{
    private static readonly string Output = Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "crates", "hub-render", "tests", "reference"));
    private static bool Enabled => Environment.GetEnvironmentVariable("HUB_WRITE_REFERENCE") == "1";
    private const double Margin = 24; // les ombres depassent de la carte
    private static readonly Size Screen = new(1920, 1080);

    /// <summary>Faux bureau : degrade, formes colorees et « fenetres » claires avec des lignes de texte.</summary>
    internal static BitmapSource SyntheticDesktop()
    {
        var v = new DrawingVisual();
        using (var dc = v.RenderOpen())
        {
            dc.DrawRectangle(new LinearGradientBrush(Color.FromRgb(0x1B, 0x2A, 0x6B), Color.FromRgb(0x7A, 0x2E, 0x8E), 35), null, new Rect(Screen));
            dc.DrawEllipse(new SolidColorBrush(Color.FromRgb(0xF2, 0x9E, 0x38)), null, new Point(420, 300), 260, 260);
            dc.DrawEllipse(new SolidColorBrush(Color.FromRgb(0x2E, 0xC4, 0xB6)), null, new Point(1500, 760), 340, 220);
            dc.DrawRectangle(new SolidColorBrush(Color.FromRgb(0xF4, 0xF5, 0xF7)), null, new Rect(980, 120, 760, 460));
            dc.DrawRectangle(new SolidColorBrush(Color.FromRgb(0x2B, 0x2D, 0x31)), null, new Rect(980, 120, 760, 40));
            for (var i = 0; i < 12; i++)
                dc.DrawRectangle(new SolidColorBrush(Color.FromRgb(0x30, 0x33, 0x3A)), null, new Rect(1010, 190 + i * 30, 300 + (i * 97 % 380), 10));
            dc.DrawRectangle(new SolidColorBrush(Color.FromRgb(0x10, 0x12, 0x18)), null, new Rect(0, 1032, 1920, 48)); // barre des taches
        }
        var bmp = new RenderTargetBitmap((int)Screen.Width, (int)Screen.Height, 96, 96, PixelFormats.Pbgra32);
        bmp.Render(v);
        bmp.Freeze();
        return bmp;
    }

    /// <summary>Scenes de cartes ; les memes sont decrites cote Rust (tests/reference/scenes.json).</summary>
    internal static readonly (string Name, Rect Card, WidgetStyle Style, bool Advanced, Point? Pointer)[] Scenes =
    {
        ("carte-verre", new Rect(200, 150, 360, 220), new WidgetStyle(), true, null),
        ("carte-verre-fond-clair", new Rect(1100, 200, 420, 260), new WidgetStyle(), true, null),
        ("carte-ombre-teinte", new Rect(1300, 650, 300, 180), new WidgetStyle { Background = "#3FA9F5", Opacity = 0.2, Shadow = true, Border = false, CornerRadius = 30 }, true, null),
        ("carte-petite", new Rect(620, 560, 150, 110), new WidgetStyle(), true, null),
        ("carte-sans-effets", new Rect(200, 600, 360, 220), new WidgetStyle(), false, null),
        ("carte-survol", new Rect(200, 150, 360, 220), new WidgetStyle(), true, new Point(110, 70)),
    };

    private static void Save(BitmapSource b, string name)
    {
        Directory.CreateDirectory(Output);
        var enc = new PngBitmapEncoder();
        enc.Frames.Add(BitmapFrame.Create(b));
        using var f = File.Create(Path.Combine(Output, name + ".png"));
        enc.Save(f);
    }

    [Fact]
    public void ImagesDeReference()
    {
        if (!Enabled) return;
        Sta.Run(() =>
        {
            GlassTheme.Apply(new HubSettings { ReduceMotion = true }); // reflets sans animation : etat final immediat
            var desktop = SyntheticDesktop();
            Save(desktop, "bureau");
            var backdrop = GlassBackdrop.Create(desktop, new DpiScale(1, 1));
            Save(backdrop.Frosted, "verre-depoli");

            foreach (var (name, card, style, advanced, pointer) in Scenes)
            {
                var surface = new LiquidGlassSurface { Width = card.Width, Height = card.Height, Margin = new Thickness(Margin) };
                surface.ApplyStyle(style);
                var sample = new Rect(card.X / Screen.Width, card.Y / Screen.Height, card.Width / Screen.Width, card.Height / Screen.Height);
                surface.SetBackdrop(advanced ? backdrop : null, sample, advanced);
                if (pointer is { } p) surface.SetPointer(p);
                var root = new Grid { Background = Brushes.Transparent, Children = { surface } };
                var size = new Size(card.Width + 2 * Margin, card.Height + 2 * Margin);
                root.Measure(size);
                root.Arrange(new Rect(size));
                root.UpdateLayout();
                var bmp = new RenderTargetBitmap((int)size.Width, (int)size.Height, 96, 96, PixelFormats.Pbgra32);
                bmp.Render(root);
                Save(bmp, name);
            }

            // fond du hub (HubWindow) : capture floutee puis assombrie, sur fond noir ; ouvert, et a mi-chemin du geste
            foreach (var (name, progress) in new[] { ("fond-hub", 1.0), ("fond-hub-geste-50", 0.5) })
            {
                var settings = new HubSettings();
                var image = new System.Windows.Controls.Image
                {
                    Source = desktop, Stretch = Stretch.Fill,
                    Effect = new System.Windows.Media.Effects.BlurEffect { RenderingBias = System.Windows.Media.Effects.RenderingBias.Performance, Radius = Math.Clamp(settings.BlurRadius, 0, 100) * progress },
                };
                var dim = new System.Windows.Shapes.Rectangle { Fill = Brushes.Black, Opacity = Math.Clamp(settings.Dim, 0, 1) * progress };
                var root = new Grid { Background = Brushes.Black, Children = { image, dim } };
                root.Measure(Screen);
                root.Arrange(new Rect(Screen));
                root.UpdateLayout();
                var bmp = new RenderTargetBitmap((int)Screen.Width, (int)Screen.Height, 96, 96, PixelFormats.Pbgra32);
                bmp.Render(root);
                Save(bmp, name);
            }

            // cartes sans verre liquide (WidgetHost.ApplyStyle) : fond, contour, ombre portee WPF
            foreach (var (name, style) in PlainScenes)
            {
                var color = TextStyleResolver.ParseColor(style.Background) ?? Colors.White;
                var card = new Border
                {
                    Width = 360, Height = 220, Margin = new Thickness(32),
                    Background = new SolidColorBrush(color) { Opacity = Math.Clamp(style.Opacity, 0, 1) },
                    BorderBrush = new SolidColorBrush(Color.FromArgb(0x1F, 0xFF, 0xFF, 0xFF)),
                    BorderThickness = new Thickness(style.Border ? 1 : 0),
                    CornerRadius = new CornerRadius(Math.Max(0, style.CornerRadius)),
                    Effect = style.Shadow ? new System.Windows.Media.Effects.DropShadowEffect { BlurRadius = 24, ShadowDepth = 6, Opacity = 0.45 } : null,
                };
                RenderElement(new Grid { Background = Brushes.Transparent, Children = { card } }, new Size(424, 284), name);
            }

            // mode edition (WidgetHost) : contour, croix pour retirer, poignee
            foreach (var (name, overlap) in new[] { ("edition-carte", false), ("edition-carte-chevauche", true) })
            {
                var host = new Grid { Width = 300, Height = 180, Margin = new Thickness(24) };
                host.Children.Add(new Border
                {
                    BorderThickness = new Thickness(1.5), CornerRadius = new CornerRadius(22),
                    BorderBrush = new SolidColorBrush(overlap ? Color.FromArgb(0xC0, 0xFF, 0x5A, 0x5A) : Color.FromArgb(0x59, 0xFF, 0xFF, 0xFF)),
                });
                var grip = new Border { Width = 22, Height = 22, Opacity = 0.66, Background = Brushes.Transparent, HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Bottom,
                    Child = new System.Windows.Shapes.Path { Data = System.Windows.Media.Geometry.Parse("M14,4 L4,14 M14,9 L9,14"), Stroke = Brushes.White, StrokeThickness = 1.5 } };
                host.Children.Add(grip);
                var remove = new Border
                {
                    Width = 24, Height = 24, Margin = new Thickness(-9, -9, 0, 0), HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top,
                    Background = new SolidColorBrush(Color.FromArgb(0xE6, 0x2A, 0x2A, 0x32)), BorderBrush = new SolidColorBrush(Color.FromArgb(0x55, 0xFF, 0xFF, 0xFF)),
                    BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(12),
                    Child = new System.Windows.Shapes.Path { Data = System.Windows.Media.Geometry.Parse("M8,8 L16,16 M16,8 L8,16"), Stroke = Brushes.White, StrokeThickness = 1.6 },
                };
                host.Children.Add(remove);
                RenderElement(new Grid { Background = Brushes.Transparent, Children = { host } }, new Size(348, 228), name);
            }

            // bouton de la barre des taches (TaskbarButton) : carre bleu de 24 dans 32
            RenderElement(new Grid
            {
                Background = Brushes.Transparent, Width = 32, Height = 32,
                Children = { new Border { Width = 24, Height = 24, CornerRadius = new CornerRadius(7),
                    Background = new SolidColorBrush(Color.FromRgb(0x3F, 0xA9, 0xF5)),
                    BorderBrush = new SolidColorBrush(Color.FromArgb(0x99, 0xFF, 0xFF, 0xFF)), BorderThickness = new Thickness(1.5) } },
            }, new Size(32, 32), "bouton-barre");

            // barre « Mode edition » (HubWindow.BuildEditBar) avec le style de bouton de Dark.xaml
            foreach (var (name, canUndo) in new[] { ("edition-barre", false), ("edition-barre-annuler", true) })
                RenderElement(new Grid { Background = Brushes.Transparent, Width = 900, Height = 70, UseLayoutRounding = true, Children = { EditBar(canUndo) } }, new Size(900, 70), name); // comme HubWindow

            // icones : planche de toutes les icones, 10 par ligne, cases de 32 (taille 24) ou 24 (taille 16)
            foreach (var (name, size, cell) in new[] { ("icones-24", 24.0, 32.0), ("icones-16", 16.0, 24.0) })
            {
                var canvas = new Canvas { Background = Brushes.Transparent, Width = 10 * cell, Height = 3 * cell };
                for (var i = 0; i < IconNames.Length; i++)
                {
                    var icon = Hub.Widgets.Icons.Shape(IconNames[i], size);
                    Canvas.SetLeft(icon, i % 10 * cell + (cell - size) / 2);
                    Canvas.SetTop(icon, i / 10 * cell + (cell - size) / 2);
                    canvas.Children.Add(icon);
                }
                RenderElement(canvas, new Size(10 * cell, 3 * cell), name);
            }

            foreach (var t in TextScenes)
            {
                var tb = new TextBlock
                {
                    Text = t.Upper ? t.Text.ToUpper(System.Globalization.CultureInfo.CurrentCulture) : t.Text,
                    FontFamily = new FontFamily(t.Font), FontSize = t.Size, FontWeight = FontWeight.FromOpenTypeWeight(t.Weight),
                    FontStyle = t.Italic ? FontStyles.Italic : FontStyles.Normal,
                    TextDecorations = t.Underline ? TextDecorations.Underline : null,
                    Foreground = new SolidColorBrush((Color)ColorConverter.ConvertFromString(t.Color)), Opacity = t.Opacity,
                    TextTrimming = TextTrimming.CharacterEllipsis, Margin = new Thickness(8),
                    HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top,
                };
                if (t.Width > 0) tb.Width = t.Width;
                RenderElement(new Grid { Background = Brushes.Transparent, Children = { tb } }, new Size(440, 100), t.Name);
            }

            foreach (var (name, progress, accent, advanced) in ProgressScenes)
            {
                var bar = new GlassProgressBar { Width = 300, Height = 20, Margin = new Thickness(Margin) };
                bar.SetAppearance(accent, advanced);
                bar.SetProgress(progress, animate: false);
                var root = new Grid { Background = Brushes.Transparent, Children = { bar } };
                var size = new Size(300 + 2 * Margin, 20 + 2 * Margin);
                root.Measure(size);
                root.Arrange(new Rect(size));
                root.UpdateLayout();
                var bmp = new RenderTargetBitmap((int)size.Width, (int)size.Height, 96, 96, PixelFormats.Pbgra32);
                bmp.Render(root);
                Save(bmp, name);
            }
        });
    }

    private static readonly string Theme = Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "src", "Hub", "Themes", "Dark.xaml"));

    /// <summary>Vraies boites de dialogue C#, avec le vrai theme Dark.xaml, affichees hors ecran puis rendues.</summary>
    [Fact]
    public void ImagesDeReference_Dialogues()
    {
        if (!Enabled) return;
        Sta.Run(() =>
        {
            if (Application.Current == null) _ = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
            if (Application.Current!.Resources.MergedDictionaries.Count == 0)
                using (var f = File.OpenRead(Theme))
                    Application.Current.Resources.MergedDictionaries.Add((ResourceDictionary)System.Windows.Markup.XamlReader.Load(f));
            var owner = new Window { Left = -20000, Top = -20000, Width = 10, Height = 10, ShowInTaskbar = false, WindowStyle = WindowStyle.None, ShowActivated = false };
            owner.Show();
            void Shot(Window dialog, string name, Action<Window>? before = null)
            {
                dialog.Left = -20000; dialog.Top = -20000; dialog.WindowStartupLocation = WindowStartupLocation.Manual; dialog.ShowActivated = false;
                dialog.Show();
                before?.Invoke(dialog);
                dialog.UpdateLayout();
                var content = (FrameworkElement)dialog.Content;
                var bmp = new RenderTargetBitmap((int)Math.Ceiling(content.ActualWidth), (int)Math.Ceiling(content.ActualHeight), 96, 96, PixelFormats.Pbgra32);
                bmp.Render(content);
                Save(bmp, name);
                dialog.Close();
            }
            Shot(new WidgetPicker(owner, Hub.Widgets.WidgetCatalog.All), "dialogue-ajouter");
            Shot(new WidgetPicker(owner, Hub.Widgets.WidgetCatalog.All), "dialogue-ajouter-recherche", d =>
                FindChild<TextBox>(d)!.Text = "me");
            Shot(new HubSettingsDialog(owner, new HubSettings()), "dialogue-reglages-hub");
            Shot(new UninstallDialog(owner), "dialogue-desinstaller");
            var update = UpdateInfo.Parse("""{"tag_name":"v1.0.4","body":"Le hub vérifie aussi les mises à jour à chaque ouverture.","assets":[{"name":"Hub.exe","browser_download_url":"https://github.com/H3hsyx/hub-app/releases/download/v1.0.4/Hub.exe"},{"name":"Hub.exe.sha256","browser_download_url":"https://github.com/H3hsyx/hub-app/releases/download/v1.0.4/Hub.exe.sha256"}]}""")!;
            Shot(new UpdateDialog(owner, update, new Version(1, 0, 3)), "dialogue-mise-a-jour");
            var widgets = new[] { "clock", "notes", "pc", "notifications", "youtube", "sites", "apps", "twitch", "weather", "music" }
                .Select(t => new WidgetInstance { Type = t }).ToList();
            Shot(new TemplatesDialog(owner, widgets, new Size(1920, 1080), _ => { }), "dialogue-modeles");

            // reglages d'un widget, onglet « Carte » (widget d'essai sans parties de texte ni options)
            foreach (var (name, style) in new[]
            {
                ("dialogue-carte", new WidgetStyle()),
                ("dialogue-carte-perso", new WidgetStyle { LiquidGlass = false, Background = "#64B5F6", Opacity = 0.3, CornerRadius = 12, Border = false, Shadow = true }),
            })
            {
                var host = new WidgetHost(new WidgetInstance { Type = "clock", Style = style }, new BareWidget());
                Shot(new WidgetSettingsDialog(owner, host, "Horloge"), name);
            }

            // menu du clic droit d'une carte (WidgetHost) : rendu par le modele ContextMenu de Dark.xaml
            foreach (var (name, hover) in new[] { ("menu-carte", -1), ("menu-carte-survol", 1) })
            {
                var menu = new ContextMenu();
                var i = 0;
                foreach (var (header, danger) in new[] { ("Réglages", false), ("Dupliquer", false), ("Mettre devant", false), ("Retirer", true) })
                {
                    var item = new MenuItem { Header = header };
                    if (danger) item.Style = (Style)Application.Current.FindResource("Hub.DangerMenuItem");
                    menu.Items.Add(item);
                    i++;
                }
                menu.Placement = System.Windows.Controls.Primitives.PlacementMode.Absolute;
                menu.HorizontalOffset = -20000; menu.VerticalOffset = -20000;
                menu.IsOpen = true;
                menu.UpdateLayout();
                if (hover >= 0)
                {
                    var bd = (Border)((MenuItem)menu.Items[hover]).Template.FindName("bd", (MenuItem)menu.Items[hover]);
                    bd.Background = (Brush)Application.Current.FindResource("Hub.Hover"); // etat survole du modele
                }
                menu.UpdateLayout();
                var bmp = new RenderTargetBitmap((int)Math.Ceiling(menu.ActualWidth), (int)Math.Ceiling(menu.ActualHeight), 96, 96, PixelFormats.Pbgra32);
                bmp.Render(menu);
                Save(bmp, name);
                menu.IsOpen = false;
            }
            owner.Close();
        });
    }

    /// <summary>Widget minimal : ni parties de texte ni options (seul l'onglet « Carte » s'affiche).</summary>
    private sealed class BareWidget : IWidget
    {
        public FrameworkElement View { get; } = new Grid();
        public void Resume() { }
        public void Pause() { }
        public FrameworkElement? CreateSettingsView() => null;
        public void ApplyOptions() { }
    }

    private static T? FindChild<T>(DependencyObject d) where T : DependencyObject
    {
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(d); i++)
        {
            var c = VisualTreeHelper.GetChild(d, i);
            if (c is T t) return t;
            if (FindChild<T>(c) is { } found) return found;
        }
        return null;
    }

    private static ControlTemplate FlatButton()
    {
        var bd = new FrameworkElementFactory(typeof(Border));
        bd.SetValue(Border.BackgroundProperty, new TemplateBindingExtension(Control.BackgroundProperty));
        bd.SetValue(Border.CornerRadiusProperty, new CornerRadius(7));
        bd.SetValue(Border.PaddingProperty, new TemplateBindingExtension(Control.PaddingProperty));
        var cp = new FrameworkElementFactory(typeof(ContentPresenter));
        cp.SetValue(FrameworkElement.HorizontalAlignmentProperty, HorizontalAlignment.Center);
        cp.SetValue(FrameworkElement.VerticalAlignmentProperty, VerticalAlignment.Center);
        bd.AppendChild(cp);
        return new ControlTemplate(typeof(Button)) { VisualTree = bd };
    }

    private static Border EditBar(bool canUndo)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal };
        row.Children.Add(new TextBlock
        {
            Text = "Mode édition · glisse pour déplacer, coin pour redimensionner, Alt pour placer librement",
            Foreground = Brushes.White, Opacity = 0.85, FontSize = 13, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(4, 0, 14, 0),
        });
        Button Pill(string text, bool enabled, bool primary = false) => new()
        {
            Content = text, Margin = new Thickness(4, 0, 0, 0), Padding = new Thickness(12, 5, 12, 5), FontSize = 13, Template = FlatButton(),
            Foreground = primary ? new SolidColorBrush(Color.FromRgb(0x11, 0x11, 0x11)) : new SolidColorBrush(Color.FromRgb(0xAA, 0xAA, 0xAA)),
            Background = primary ? new SolidColorBrush(Color.FromRgb(0xE6, 0xE6, 0xE6)) : Brushes.Transparent,
            IsEnabled = enabled, Opacity = enabled ? 1 : 0.4,
        };
        row.Children.Add(Pill("Annuler", canUndo));
        row.Children.Add(Pill("Rétablir", false));
        row.Children.Add(Pill("Terminer", true, primary: true));
        var bar = new Border
        {
            Child = row, Background = new SolidColorBrush(Color.FromArgb(0xE0, 0x1E, 0x1D, 0x25)),
            BorderBrush = new SolidColorBrush(Color.FromArgb(0x30, 0xFF, 0xFF, 0xFF)), BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(14), Padding = new Thickness(10, 6, 6, 6),
            HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, 16, 0, 0),
        };
        bar.SetValue(TextElement.FontFamilyProperty, GlassTheme.Font); // police de la fenetre du hub
        return bar;
    }

    private static void RenderElement(FrameworkElement root, Size size, string name)
    {
        root.Measure(size);
        root.Arrange(new Rect(size));
        root.UpdateLayout();
        var bmp = new RenderTargetBitmap((int)size.Width, (int)size.Height, 96, 96, PixelFormats.Pbgra32);
        bmp.Render(root);
        Save(bmp, name);
    }

    internal static readonly (string Name, WidgetStyle Style)[] PlainScenes =
    {
        ("carte-simple", new WidgetStyle { LiquidGlass = false }),
        ("carte-simple-ombre", new WidgetStyle { LiquidGlass = false, Background = "#3FA9F5", Opacity = 0.6, CornerRadius = 12, Border = false, Shadow = true }),
        ("carte-simple-carree", new WidgetStyle { LiquidGlass = false, Background = "#80FF5A5A", Opacity = 1, CornerRadius = 0, Border = true, Shadow = true }),
    };

    internal static readonly string[] IconNames =
    {
        "clock", "music", "apps", "bell", "pc", "sun", "timer", "calendar", "note", "globe", "video", "live", "volume", "mute", "lock",
        "moon", "camera", "layout", "move", "search", "plus", "gear", "close", "prev", "next", "play", "pause", "reset", "chevronLeft", "chevronRight",
    };

    internal static readonly (string Name, string Text, string Font, double Size, int Weight, bool Italic, bool Underline, bool Upper, string Color, double Opacity, double Width)[] TextScenes =
    {
        ("texte-corps", "Météo à Brest — 14 °C, nuageux", "Segoe UI Variable Text, Segoe UI", 14, 400, false, false, false, "#FFFFFF", 1, 0),
        ("texte-titre", "Spotify", "Segoe UI Variable Text, Segoe UI", 13, 600, false, false, true, "#FFFFFF", 1, 0),
        ("texte-heure", "14:37", "Segoe UI Variable Text, Segoe UI", 64, 300, false, false, false, "#FFFFFF", 1, 0),
        ("texte-petit", "Mis à jour il y a 5 min", "Segoe UI Variable Text, Segoe UI", 11, 400, false, false, false, "#FFFFFF", 0.7, 0),
        ("texte-style", "Notes importantes", "Segoe UI Variable Text, Segoe UI", 18, 700, true, true, false, "#FFD54F", 1, 0),
        ("texte-coupe", "Un titre de vidéo beaucoup trop long pour la carte", "Segoe UI Variable Text, Segoe UI", 13, 400, false, false, false, "#FFFFFF", 1, 180),
        ("texte-consolas", "Consolas 0123 {}[]", "Consolas", 14, 400, false, false, false, "#3FA9F5", 1, 0),
    };

    internal static readonly (string Name, double Progress, Color? Accent, bool Advanced)[] ProgressScenes =
    {
        ("progression-0", 0, null, true),
        ("progression-40", 0.4, null, true),
        ("progression-100-vert", 1.0, Color.FromRgb(0x1D, 0xB9, 0x54), true),
        ("progression-40-simple", 0.4, null, false),
    };
}
