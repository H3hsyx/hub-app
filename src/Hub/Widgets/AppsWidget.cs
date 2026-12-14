using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text.Json;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Imaging;
using Hub.Core;
using Hub.Windows;

namespace Hub.Widgets;

/// <summary>Id = identifiant shell:AppsFolder : programme classique OU appli du Store.</summary>
public sealed record AppEntry(string Name, string Id);

public static class AppList
{
    public static List<AppEntry> Parse(string? json)
    {
        if (string.IsNullOrWhiteSpace(json)) return new();
        try
        {
            return (JsonSerializer.Deserialize<List<AppEntry>>(json) ?? new())
                .Where(a => a is { Name.Length: > 0, Id.Length: > 0 }).ToList(); // nom vide : plantait l'affichage
        }
        catch (JsonException) { return new(); }
    }

    public static string Serialize(IEnumerable<AppEntry> apps) => JsonSerializer.Serialize(apps);

    public static int Wrap(int i, int n) => n <= 0 ? 0 : ((i % n) + n) % n;

    /// <summary>Place de l'appli i par rapport a celle du centre, la liste bouclant (-2 = deux crans a gauche).</summary>
    public static int Offset(int i, int current, int n)
    {
        var d = Wrap(i - current, n);
        return d > n / 2 ? d - n : d;
    }
}

/// <summary>
/// Choix : tout passe par shell:AppsFolder, qui couvre d'un coup les programmes classiques,
/// les raccourcis du menu Demarrer et les applis du Store, avec leurs icones.
/// </summary>
internal static class ShellApps
{
    /// <summary>Toutes les applis installees, triees par nom. A appeler sur le fil UI (COM).</summary>
    public static List<AppEntry> AllInstalled()
    {
        var list = new List<AppEntry>();
        try
        {
            dynamic shell = Activator.CreateInstance(Type.GetTypeFromProgID("Shell.Application")!)!;
            foreach (var item in shell.NameSpace("shell:AppsFolder").Items())
            {
                string name = item.Name, id = item.Path;
                if (!string.IsNullOrWhiteSpace(name) && !string.IsNullOrWhiteSpace(id)) list.Add(new AppEntry(name, id));
            }
        }
        catch (Exception e) when (e is COMException or Microsoft.CSharp.RuntimeBinder.RuntimeBinderException or InvalidCastException) { }
        return list.OrderBy(a => a.Name, StringComparer.CurrentCultureIgnoreCase).ToList();
    }

    public static ImageSource? Icon(string id, int size)
    {
        if (SHCreateItemFromParsingName("shell:AppsFolder\\" + id, IntPtr.Zero, typeof(IShellItemImageFactory).GUID, out var obj) != 0) return null;
        var factory = (IShellItemImageFactory)obj;
        try
        {
            if (factory.GetImage(new SIZE { cx = size, cy = size }, SIIGBF_BIGGERSIZEOK, out var hbmp) != 0) return null;
            try { return ToBitmapSource(hbmp); }
            finally { DeleteObject(hbmp); }
        }
        catch (COMException) { return null; }
        finally { Marshal.ReleaseComObject(factory); }
    }

    /// <summary>Logo haute definition d'une appli du Store (id « famille!appli ») ; null si introuvable.</summary>
    public static async Task<ImageSource?> PackagedLogoAsync(string id, int size)
    {
        var bang = id.IndexOf('!');
        if (bang <= 0) return null;
        try
        {
            var package = new global::Windows.Management.Deployment.PackageManager().FindPackagesForUser("", id[..bang]).FirstOrDefault();
            if (package == null) return null;
            // les fichiers « targetsize » sans fond sont ceux de la barre des taches : nets et sans marge
            if (UnplatedLogo(package.InstalledPath, id[(bang + 1)..], size) is { } file)
                return Decode(await File.ReadAllBytesAsync(file), size);
            foreach (var entry in await package.GetAppListEntriesAsync())
            {
                if (!string.Equals(entry.AppUserModelId, id, StringComparison.OrdinalIgnoreCase)) continue;
                using var winrt = await entry.DisplayInfo.GetLogo(new global::Windows.Foundation.Size(size, size)).OpenReadAsync();
                using var stream = new MemoryStream();
                await winrt.AsStreamForRead().CopyToAsync(stream);
                return Decode(stream.ToArray(), size);
            }
        }
        catch (Exception) { } // paquet systeme protege, fichier absent… : on garde l'icone du shell
        return null;
    }

    private static BitmapImage Decode(byte[] data, int size)
    {
        var bmp = new BitmapImage();
        bmp.BeginInit();
        bmp.CacheOption = BitmapCacheOption.OnLoad;
        bmp.DecodePixelWidth = size;
        bmp.StreamSource = new MemoryStream(data);
        bmp.EndInit();
        bmp.Freeze();
        return bmp;
    }

    /// <summary>Square44x44Logo du manifeste, variante « targetsize-N_altform-unplated » la plus proche (>= size).</summary>
    internal static string? UnplatedLogo(string installDir, string appId, int size)
    {
        var manifest = System.Xml.Linq.XDocument.Load(Path.Combine(installDir, "AppxManifest.xml"));
        var app = manifest.Descendants().FirstOrDefault(e => e.Name.LocalName == "Application" && (string?)e.Attribute("Id") == appId);
        var rel = app?.Descendants().Select(e => (string?)e.Attribute("Square44x44Logo")).FirstOrDefault(v => v != null);
        if (rel == null) return null;
        var logo = Path.Combine(installDir, rel);
        var folder = Path.GetDirectoryName(logo)!;
        if (!Directory.Exists(folder)) return null;
        var stem = Path.GetFileNameWithoutExtension(logo);
        var found = Directory.EnumerateFiles(folder, stem + ".*targetsize-*_altform-unplated.png")
            .Select(f => (f, m: System.Text.RegularExpressions.Regex.Match(Path.GetFileName(f), @"targetsize-(\d+)_altform-unplated\.png$", System.Text.RegularExpressions.RegexOptions.IgnoreCase)))
            .Where(x => x.m.Success && !x.f.Contains("contrast-", StringComparison.OrdinalIgnoreCase))
            .Select(x => (x.f, n: int.Parse(x.m.Groups[1].Value)))
            .OrderBy(x => x.n < size ? 1 : 0).ThenBy(x => x.n < size ? -x.n : x.n) // la plus petite assez grande, sinon la plus grande
            .ToList();
        return found.Count > 0 ? found[0].f : null;
    }

    private static readonly Dictionary<string, ImageSource?> Logos = new(StringComparer.OrdinalIgnoreCase);
    private static List<AppEntry>? _installed;

    /// <summary>
    /// Logo de l'appli qui joue (identifiant des commandes multimedia : « Spotify.exe », « MSEdge », « SpotifyAB…!Spotify »…).
    /// Garde en memoire : la liste des applis n'est lue qu'une fois, et seulement si l'identifiant direct ne suffit pas.
    /// </summary>
    public static ImageSource? LogoFor(string? appId, int size = 96) // 32 px : Windows donne une icone basse definition
    {
        if (string.IsNullOrWhiteSpace(appId)) return null;
        if (Logos.TryGetValue(appId, out var cached)) return cached;
        var logo = Icon(appId, size);
        if (logo == null)
        {
            var name = System.IO.Path.GetFileNameWithoutExtension(appId.Split('!')[0]);
            _installed ??= AllInstalled();
            var match = _installed.FirstOrDefault(a => a.Id.EndsWith(appId, StringComparison.OrdinalIgnoreCase))
                        ?? _installed.FirstOrDefault(a => a.Name.Equals(name, StringComparison.OrdinalIgnoreCase))
                        ?? _installed.FirstOrDefault(a => name.Length >= 3 && a.Name.Contains(name, StringComparison.OrdinalIgnoreCase));
            if (match != null) logo = Icon(match.Id, size);
        }
        return Logos[appId] = logo;
    }

    public static bool Launch(string id)
    {
        // explorer.exe n'echoue jamais sur un id inconnu : on verifie d'abord que l'appli existe
        if (SHCreateItemFromParsingName("shell:AppsFolder\\" + id, IntPtr.Zero, typeof(IShellItemImageFactory).GUID, out var obj) != 0) return false;
        Marshal.ReleaseComObject(obj);
        try
        {
            Process.Start(new ProcessStartInfo("explorer.exe", "shell:AppsFolder\\" + id) { UseShellExecute = true })?.Dispose();
            return true;
        }
        catch (Exception e) when (e is System.ComponentModel.Win32Exception or InvalidOperationException) { return false; }
    }

    // l'image du shell est un DIB 32 bits avec transparence (prémultipliée) : on copie les pixels pour la garder
    private static BitmapSource? ToBitmapSource(IntPtr hbmp)
    {
        if (GetObject(hbmp, Marshal.SizeOf<BITMAP>(), out var bm) == 0 || bm.bmBitsPixel != 32 || bm.bmBits == IntPtr.Zero)
            return Imaging.CreateBitmapSourceFromHBitmap(hbmp, IntPtr.Zero, Int32Rect.Empty, BitmapSizeOptions.FromEmptyOptions());
        int w = bm.bmWidth, h = Math.Abs(bm.bmHeight), stride = bm.bmWidthBytes;
        var pixels = new byte[stride * h];
        Marshal.Copy(bm.bmBits, pixels, 0, pixels.Length);
        var src = BitmapSource.Create(w, h, 96, 96, PixelFormats.Pbgra32, null, pixels, stride);
        // DIB « de bas en haut » : on retourne l'image
        BitmapSource result = bm.bmHeight > 0 ? new TransformedBitmap(src, new ScaleTransform(1, -1)) : src;
        result.Freeze();
        return result;
    }

    private const int SIIGBF_BIGGERSIZEOK = 0x1;
    [StructLayout(LayoutKind.Sequential)] private struct SIZE { public int cx, cy; }
    [StructLayout(LayoutKind.Sequential)]
    private struct BITMAP { public int bmType, bmWidth, bmHeight, bmWidthBytes; public ushort bmPlanes, bmBitsPixel; public IntPtr bmBits; }

    [ComImport, Guid("bcc18b79-ba16-442f-80c4-8a59c30c463b"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IShellItemImageFactory { [PreserveSig] int GetImage(SIZE size, int flags, out IntPtr phbm); }

    [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = true)]
    private static extern int SHCreateItemFromParsingName(string path, IntPtr bindCtx, [MarshalAs(UnmanagedType.LPStruct)] Guid riid,
                                                           [MarshalAs(UnmanagedType.Interface)] out object item);
    [DllImport("gdi32.dll")] private static extern bool DeleteObject(IntPtr obj);
    [DllImport("gdi32.dll")] private static extern int GetObject(IntPtr h, int size, out BITMAP bm);
}

/// <summary>
/// Carrousel : l'appli au centre en grand, deux de chaque cote plus petites ; la molette fait defiler.
/// Clic au centre = lancer, clic sur une appli de cote = la mettre au centre.
/// </summary>
public sealed class AppsWidget : IWidget
{
    private const double Tile = 64;
    private static readonly double[] Xs = { 0, 66, 114 };       // ecart au centre, par rang
    private static readonly double[] Scales = { 1, 0.66, 0.5 };
    private static readonly double[] Fades = { 1, 0.85, 0.5 };
    private static readonly Duration Slide = TimeSpan.FromMilliseconds(260);
    private static readonly IEasingFunction Ease = new CubicEase { EasingMode = EasingMode.EaseOut };

    private readonly WidgetInstance _instance;
    private readonly Grid _stage = new() { Height = 92, ClipToBounds = true, Background = Brushes.Transparent };
    private readonly Border _halo = new()
    {
        Width = Tile + 20, Height = Tile + 20, CornerRadius = new CornerRadius(24),
        Background = new SolidColorBrush(Color.FromArgb(0x26, 0, 0, 0)),
        BorderBrush = new SolidColorBrush(Color.FromArgb(0x1F, 0xFF, 0xFF, 0xFF)), BorderThickness = new Thickness(1),
    };
    private readonly TextBlock _name;
    private readonly FrameworkElement _empty;
    private readonly StackPanel _dots = new() { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(0, 6, 0, 0) };
    private readonly List<(AppEntry app, Border view)> _items = new();
    private int[] _offsets = Array.Empty<int>();
    private int _current, _wheel;

    public AppsWidget(WidgetInstance instance)
    {
        _instance = instance;
        Parts = new TextParts(instance);
        var title = Parts.DefineHeader("Applications", "apps", Color.FromRgb(0x3F, 0x7B, 0xF5));
        Parts.Define("name", "Nom de l'appli", new TextDefaults(13, FontWeights.SemiBold));
        _name = Parts.Create("name");
        _name.HorizontalAlignment = HorizontalAlignment.Center;
        _name.TextTrimming = TextTrimming.CharacterEllipsis;
        _empty = WidgetUi.EmptyState("apps", "Aucune application", "Clic droit › Réglages pour en choisir");
        _stage.Children.Add(_halo);
        _stage.SizeChanged += (_, _) => Layout(animate: false);

        var body = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        body.Children.Add(_empty);
        body.Children.Add(_stage);
        body.Children.Add(_name);
        body.Children.Add(_dots);
        var root = new DockPanel { Background = Brushes.Transparent }; // fond : la molette marche partout sur la carte
        DockPanel.SetDock(title, Dock.Top);
        root.Children.Add(title);
        root.Children.Add(body);
        root.MouseWheel += OnWheel;
        View = root;
        Build(); // icones chargees une fois : aucun travail hub ferme
    }

    public FrameworkElement View { get; }
    public TextParts Parts { get; }
    public void Resume() { }
    public void Pause() { }
    public void ApplyOptions() => Build();

    private void Build()
    {
        foreach (var (_, view) in _items) _stage.Children.Remove(view);
        _items.Clear();
        var apps = AppList.Parse(_instance.Options.GetValueOrDefault("apps"));
        var empty = apps.Count == 0;
        _empty.Visibility = empty ? Visibility.Visible : Visibility.Collapsed;
        foreach (var e in new UIElement[] { _stage, _name, _dots }) e.Visibility = empty ? Visibility.Collapsed : Visibility.Visible;
        foreach (var app in apps)
        {
            var view = AppTile(app);
            _items.Add((app, view));
            _stage.Children.Add(view);
        }
        _current = Math.Clamp(_current, 0, Math.Max(0, apps.Count - 1));
        _offsets = new int[apps.Count];
        for (var i = 0; i < _offsets.Length; i++) _offsets[i] = 1000; // premiere pose : pas d'animation
        Layout(animate: false);
    }

    private Border AppTile(AppEntry app)
    {
        var icon = (UIElement?)(ShellApps.Icon(app.Id, 96) is { } img ? new Image { Source = img, Width = Tile, Height = Tile } : null)
                   ?? WidgetUi.Text(app.Name is { Length: > 0 } n ? n[..1] : "?", 28);
        if (icon is FrameworkElement fe) { fe.HorizontalAlignment = HorizontalAlignment.Center; fe.VerticalAlignment = VerticalAlignment.Center; }
        // appli du Store : le shell ne donne que 44 px (floue en grand) -> vrai logo du paquet, charge ensuite
        if (icon is Image shown && app.Id.Contains('!')) _ = SharpenAsync(shown, app.Id);
        var view = new Border
        {
            Width = Tile, Height = Tile, Child = icon, Cursor = Cursors.Hand, ToolTip = app.Name, Background = Brushes.Transparent,
            RenderTransformOrigin = new Point(0.5, 0.5),
            RenderTransform = new TransformGroup { Children = { new ScaleTransform(), new TranslateTransform() } },
        };
        RenderOptions.SetBitmapScalingMode(view, BitmapScalingMode.HighQuality);
        view.MouseLeftButtonDown += (_, e) => e.Handled = true; // un clic ne doit pas deplacer le widget
        view.MouseLeftButtonUp += (_, e) =>
        {
            e.Handled = true;
            var index = _items.FindIndex(t => t.view == view);
            if (index != _current) { _current = index; Layout(animate: true); return; }
            if (ShellApps.Launch(app.Id)) (Window.GetWindow(View) as HubWindow)?.CloseHub();
            else view.ToolTip = new ToolTip { Content = "Impossible d'ouvrir cette application", PlacementTarget = view, IsOpen = true };
        };
        return view;
    }

    private static async Task SharpenAsync(Image image, string id)
    {
        if (await ShellApps.PackagedLogoAsync(id, 128) is { } logo) image.Source = logo;
    }

    private void OnWheel(object sender, MouseWheelEventArgs e)
    {
        if (_items.Count < 2) return;
        e.Handled = true;
        _wheel += e.Delta; // pave tactile : petits pas cumules jusqu'a un cran
        var steps = _wheel / Mouse.MouseWheelDeltaForOneLine;
        if (steps == 0) return;
        _wheel -= steps * Mouse.MouseWheelDeltaForOneLine;
        _current = AppList.Wrap(_current - steps, _items.Count); // molette vers soi = appli de droite au centre
        Layout(animate: true);
    }

    private void Layout(bool animate)
    {
        var n = _items.Count;
        if (n == 0) return;
        animate &= Hub.Windows.GlassTheme.Animations;
        var k = _stage.ActualWidth > 0 ? Math.Clamp(_stage.ActualWidth / 290, 0.6, 1.25) : 1;
        for (var i = 0; i < n; i++)
        {
            var view = _items[i].view;
            var d = AppList.Offset(i, _current, n);
            var rank = Math.Abs(d);
            var shown = rank <= 2;
            var x = Math.Sign(d) * (shown ? Xs[rank] : Xs[2] + 40) * k;
            var scale = shown ? Scales[rank] : 0.4;
            // une appli qui passe d'un bout a l'autre (liste qui boucle) apparait sur place au lieu de traverser
            var move = animate && Math.Abs(_offsets[i] - d) <= 1;
            _offsets[i] = d;
            var group = (TransformGroup)view.RenderTransform;
            Set(group.Children[0], ScaleTransform.ScaleXProperty, scale, move);
            Set(group.Children[0], ScaleTransform.ScaleYProperty, scale, move);
            Set(group.Children[1], TranslateTransform.XProperty, x, move);
            Set(view, UIElement.OpacityProperty, shown ? Fades[rank] : 0, animate);
            view.IsHitTestVisible = shown;
            Panel.SetZIndex(view, 10 - rank);
        }
        Panel.SetZIndex(_halo, 0);
        TextParts.SetText(_name, _items[_current].app.Name);
        Dots(n);
    }

    private void Dots(int n)
    {
        _dots.Children.Clear();
        if (n < 2) return;
        var on = new SolidColorBrush(Color.FromArgb(0xE6, 0xFF, 0xFF, 0xFF));
        var off = new SolidColorBrush(Color.FromArgb(0x59, 0xFF, 0xFF, 0xFF));
        for (var i = 0; i < n; i++)
        {
            var active = i == _current;
            _dots.Children.Add(new Border { Width = active ? 14 : 6, Height = 6, CornerRadius = new CornerRadius(3), Margin = new Thickness(2, 0, 2, 0), Background = active ? on : off });
        }
    }

    private static void Set(IAnimatable target, DependencyProperty property, double value, bool animate)
    {
        if (animate) { target.BeginAnimation(property, new DoubleAnimation(value, Slide) { EasingFunction = Ease }); return; }
        target.BeginAnimation(property, null);
        ((DependencyObject)target).SetValue(property, value);
    }

    public FrameworkElement? CreateSettingsView()
    {
        var count = new TextBlock { Foreground = Brushes.Gainsboro, Margin = new Thickness(0, 0, 0, 6) };
        void UpdateCount() => count.Text = $"{AppList.Parse(_instance.Options.GetValueOrDefault("apps")).Count} application(s) choisie(s)";
        UpdateCount();
        var choose = new Button { Content = "Choisir les applications…", HorizontalAlignment = HorizontalAlignment.Left, Padding = new Thickness(10, 4, 10, 4) };
        choose.Click += (_, _) =>
        {
            var picker = new AppPicker(Window.GetWindow(choose)!, AppList.Parse(_instance.Options.GetValueOrDefault("apps")));
            if (picker.ShowDialog() == true) { _instance.Options["apps"] = AppList.Serialize(picker.Chosen); UpdateCount(); }
        };
        var panel = new StackPanel();
        panel.Children.Add(count);
        panel.Children.Add(choose);
        return panel;
    }
}

/// <summary>Liste de toutes les applis installees, avec recherche et cases a cocher.</summary>
public sealed class AppPicker : DarkDialog
{
    private readonly List<AppEntry> _chosen;
    private readonly List<AppEntry> _all = ShellApps.AllInstalled();
    private readonly ListBox _list = new() { Height = 360, Width = 340 };

    public AppPicker(Window owner, List<AppEntry> current) : base("Choisir les applications", owner)
    {
        _chosen = current.ToList();
        var search = new TextBox { Width = 340, Margin = new Thickness(0, 0, 0, 8) };
        search.TextChanged += (_, _) => Fill(search.Text);
        Body.Children.Add(Label("Rechercher"));
        Body.Children.Add(search);
        VirtualizingPanel.SetIsVirtualizing(_list, true);
        Body.Children.Add(_list);
        AddButtons();
        Fill("");
    }

    /// <summary>Ordre = ordre de selection.</summary>
    public IReadOnlyList<AppEntry> Chosen => _chosen;

    private void Fill(string filter)
    {
        _list.Items.Clear();
        foreach (var app in _all.Where(a => a.Name.Contains(filter.Trim(), StringComparison.CurrentCultureIgnoreCase)))
        {
            var icon = new Image { Width = 24, Height = 24, Margin = new Thickness(0, 0, 8, 0) };
            icon.Loaded += (_, _) => icon.Source ??= ShellApps.Icon(app.Id, 32); // icone chargee seulement quand la ligne s'affiche
            var row = new StackPanel { Orientation = Orientation.Horizontal };
            row.Children.Add(icon);
            row.Children.Add(new TextBlock { Text = app.Name, VerticalAlignment = VerticalAlignment.Center });
            var box = new CheckBox { Content = row, IsChecked = _chosen.Any(c => c.Id == app.Id), VerticalContentAlignment = VerticalAlignment.Center };
            box.Click += (_, _) =>
            {
                _chosen.RemoveAll(c => c.Id == app.Id);
                if (box.IsChecked == true) _chosen.Add(app);
            };
            _list.Items.Add(box);
        }
    }
}
