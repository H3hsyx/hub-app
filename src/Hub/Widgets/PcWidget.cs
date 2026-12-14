using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;
using System.Windows.Threading;
using Hub.Core;
using Hub.Windows;

namespace Hub.Widgets;

public static class PcMath
{
    public static readonly string[] AllStats = { "cpu", "ram", "gpu", "temp", "disk", "net" };

    /// <summary>% processeur entre deux releves GetSystemTimes (le temps noyau inclut le temps inactif).</summary>
    public static double CpuPercent(ulong idle1, ulong kernel1, ulong user1, ulong idle2, ulong kernel2, ulong user2)
    {
        double idle = (double)idle2 - idle1, total = ((double)kernel2 - kernel1) + ((double)user2 - user1);
        if (total <= 0) return 0;
        return Math.Clamp((total - idle) * 100 / total, 0, 100);
    }

    public static double KelvinToCelsius(double k) => k - 273.15;

    public static IReadOnlySet<string> ParseShown(string? s)
    {
        var set = (s ?? "").Split(',', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries)
                           .Select(x => x.ToLowerInvariant()).Where(AllStats.Contains).ToHashSet();
        return set.Count > 0 ? set : AllStats.ToHashSet();
    }

    /// <summary>
    /// Tendance des derniers releves : +1 en hausse, -1 en baisse, 0 stable.
    /// Moyenne des 3 derniers contre celle des 10 precedents ; il en faut au moins 6 (pas de tendance inventee).
    /// </summary>
    public static int Trend(IReadOnlyList<double> samples, double threshold)
    {
        if (samples.Count < 6) return 0;
        var recent = samples.Skip(samples.Count - 3).Average();
        var before = samples.Take(samples.Count - 3).TakeLast(10).Average();
        return recent - before > threshold ? 1 : before - recent > threshold ? -1 : 0;
    }

    /// <summary>Debit en octets/s -> (« 1,2 », « Mo/s »).</summary>
    public static (string value, string unit) Rate(double bytesPerSecond)
    {
        var fr = CultureInfo.GetCultureInfo("fr-FR");
        return bytesPerSecond switch
        {
            >= 1_000_000 => ((bytesPerSecond / 1_000_000).ToString(bytesPerSecond >= 10_000_000 ? "0" : "0.0", fr), "Mo/s"),
            >= 1_000 => ((bytesPerSecond / 1_000).ToString("0", fr), "ko/s"),
            _ => (Math.Max(0, bytesPerSecond).ToString("0", fr), "o/s"),
        };
    }
}

/// <summary>Lecture des capteurs, sans dependance et independante de la langue de Windows.</summary>
internal sealed class PcSensors : IDisposable
{
    private IntPtr _query, _thermal, _gpu, _netIn, _netOut;

    public PcSensors()
    {
        // noms de compteurs ANGLAIS : marchent aussi sur un Windows en francais. Chaque capteur absent est simplement ignore.
        if (PdhOpenQuery(null, IntPtr.Zero, out _query) != 0) { _query = IntPtr.Zero; return; }
        _thermal = Add(@"\Thermal Zone Information(*)\Temperature");
        _gpu = Add(@"\GPU Engine(*engtype_3D)\Utilization Percentage");
        _netIn = Add(@"\Network Interface(*)\Bytes Received/sec");
        _netOut = Add(@"\Network Interface(*)\Bytes Sent/sec");
        PdhCollectQueryData(_query);
    }

    private IntPtr Add(string path) => PdhAddEnglishCounter(_query, path, IntPtr.Zero, out var counter) == 0 ? counter : IntPtr.Zero;

    /// <summary>Un releve de tous les compteurs PDH ; a appeler une fois par rafraichissement.</summary>
    public void Collect() { if (_query != IntPtr.Zero) PdhCollectQueryData(_query); }

    public static (ulong idle, ulong kernel, ulong user) SystemTimes() =>
        GetSystemTimes(out var i, out var k, out var u) ? (i, k, u) : (0, 0, 0);

    public static (double percent, double usedGb, double totalGb) Memory()
    {
        var m = new MEMORYSTATUSEX { dwLength = (uint)Marshal.SizeOf<MEMORYSTATUSEX>() };
        if (!GlobalMemoryStatusEx(ref m)) return (0, 0, 0);
        return (m.dwMemoryLoad, (m.ullTotalPhys - m.ullAvailPhys) / 1e9, m.ullTotalPhys / 1e9);
    }

    /// <summary>Plus chaude des zones thermiques ACPI (approximatif) ; null si indisponible.</summary>
    public double? TemperatureC() => Values(_thermal) is { Count: > 0 } v && v.Max() > 0 ? PcMath.KelvinToCelsius(v.Max()) : null;

    /// <summary>Utilisation 3D de la carte graphique (somme des moteurs 3D des applis) ; null si indisponible.</summary>
    public double? GpuPercent() => Values(_gpu) is { } v ? Math.Clamp(v.Sum(), 0, 100) : null;

    /// <summary>Debits recu et envoye (octets/s, toutes cartes reseau) ; null tant que deux releves n'existent pas.</summary>
    public (double down, double up)? Network() =>
        Values(_netIn) is { } d && Values(_netOut) is { } u ? (d.Sum(), u.Sum()) : null;

    public static (double percent, double freeGb) Disk(string drive)
    {
        try
        {
            var d = new DriveInfo(drive);
            return d.IsReady && d.TotalSize > 0 ? (100.0 * (d.TotalSize - d.TotalFreeSpace) / d.TotalSize, d.TotalFreeSpace / 1e9) : (0, 0);
        }
        catch (Exception e) when (e is ArgumentException or IOException or UnauthorizedAccessException) { return (0, 0); }
    }

    /// <summary>Valeurs valides de toutes les instances d'un compteur ; null si le compteur n'existe pas ou n'a pas encore de valeur.</summary>
    private List<double>? Values(IntPtr counter)
    {
        if (counter == IntPtr.Zero) return null;
        uint size = 0, count = 0;
        PdhGetFormattedCounterArray(counter, PDH_FMT_DOUBLE, ref size, ref count, IntPtr.Zero);
        if (size == 0) return null;
        var buffer = Marshal.AllocHGlobal((int)size);
        try
        {
            if (PdhGetFormattedCounterArray(counter, PDH_FMT_DOUBLE, ref size, ref count, buffer) != 0) return null;
            var itemSize = Marshal.SizeOf<PDH_FMT_COUNTERVALUE_ITEM>();
            var values = new List<double>();
            for (var i = 0; i < count; i++)
            {
                var item = Marshal.PtrToStructure<PDH_FMT_COUNTERVALUE_ITEM>(buffer + i * itemSize);
                if (item.CStatus == 0) values.Add(item.DoubleValue);
            }
            return values.Count > 0 ? values : null;
        }
        finally { Marshal.FreeHGlobal(buffer); }
    }

    public void Dispose()
    {
        if (_query != IntPtr.Zero) PdhCloseQuery(_query);
        _query = IntPtr.Zero;
    }

    private const uint PDH_FMT_DOUBLE = 0x200;
    [StructLayout(LayoutKind.Sequential)]
    private struct MEMORYSTATUSEX { public uint dwLength, dwMemoryLoad; public ulong ullTotalPhys, ullAvailPhys, ullTotalPageFile, ullAvailPageFile, ullTotalVirtual, ullAvailVirtual, ullAvailExtendedVirtual; }
    [StructLayout(LayoutKind.Explicit)]
    private struct PDH_FMT_COUNTERVALUE_ITEM { [FieldOffset(0)] public IntPtr Name; [FieldOffset(8)] public uint CStatus; [FieldOffset(16)] public double DoubleValue; }

    [DllImport("kernel32.dll")] private static extern bool GetSystemTimes(out ulong idle, out ulong kernel, out ulong user);
    [DllImport("kernel32.dll")] private static extern bool GlobalMemoryStatusEx(ref MEMORYSTATUSEX m);
    [DllImport("pdh.dll", CharSet = CharSet.Unicode)] private static extern uint PdhOpenQuery(string? source, IntPtr user, out IntPtr query);
    [DllImport("pdh.dll", CharSet = CharSet.Unicode)] private static extern uint PdhAddEnglishCounter(IntPtr query, string path, IntPtr user, out IntPtr counter);
    [DllImport("pdh.dll")] private static extern uint PdhCollectQueryData(IntPtr query);
    [DllImport("pdh.dll", CharSet = CharSet.Unicode)] private static extern uint PdhGetFormattedCounterArray(IntPtr counter, uint format, ref uint size, ref uint count, IntPtr buffer);
    [DllImport("pdh.dll")] private static extern uint PdhCloseQuery(IntPtr query);
}

/// <summary>Mini-graphique de l'historique reel (rien n'est invente : seulement les releves faits hub ouvert).</summary>
internal sealed class Sparkline : FrameworkElement
{
    private IReadOnlyList<double> _values = Array.Empty<double>();
    private double _max = 100;
    private Color _color = Colors.White;

    public void Set(IReadOnlyList<double> values, double max, Color color)
    {
        _values = values;
        _max = max > 0 ? max : 1;
        _color = color;
        InvalidateVisual();
    }

    protected override void OnRender(DrawingContext dc)
    {
        if (_values.Count < 2 || ActualWidth < 4 || ActualHeight < 4) return;
        // les releves recents a droite ; au debut la courbe s'etire sur au moins 15 releves (que des vrais points)
        double w = ActualWidth, h = ActualHeight, step = w / (Math.Max(_values.Count, 15) - 1);
        var x0 = w - step * (_values.Count - 1);
        Point P(int i) => new(x0 + i * step, h - 1 - Math.Clamp(_values[i] / _max, 0, 1) * (h - 2));
        var line = new StreamGeometry();
        using (var g = line.Open())
        {
            g.BeginFigure(P(0), false, false);
            for (var i = 1; i < _values.Count; i++) g.LineTo(P(i), true, false);
        }
        var area = new StreamGeometry();
        using (var g = area.Open())
        {
            g.BeginFigure(new Point(x0, h), true, true);
            for (var i = 0; i < _values.Count; i++) g.LineTo(P(i), true, false);
            g.LineTo(new Point(w, h), true, false);
        }
        dc.DrawGeometry(new LinearGradientBrush(Color.FromArgb(0x55, _color.R, _color.G, _color.B), Color.FromArgb(0, _color.R, _color.G, _color.B), 90), null, area);
        dc.DrawGeometry(null, new Pen(new SolidColorBrush(_color), 1.6) { LineJoin = PenLineJoin.Round }, line);
    }
}

/// <summary>
/// Moniteur du PC facon outils modernes : une tuile par mesure (valeur lisible, unite, tendance, mini-graphique,
/// couleur discrete selon les seuils). Modes compact, detaille et graphiques. Releve toutes les 2 s, hub ouvert seulement.
/// </summary>
public sealed class PcWidget : IWidget, IDisposable, IWidgetAdaptive
{
    public const int HistoryLength = 60; // 2 minutes a un releve toutes les 2 s
    private static readonly string[] Labels = { "Processeur", "Mémoire", "Carte graphique", "Température", "Disque", "Réseau" };

    private readonly WidgetInstance _instance;
    private readonly PcSensors _sensors = new();
    private readonly Decorator _body = new();
    private readonly FrameworkElement _header;
    private readonly DispatcherTimer _refresh = new() { Interval = TimeSpan.FromSeconds(2) };
    private readonly Dictionary<string, List<double>> _history = new();
    private readonly Dictionary<string, (TextBlock value, TextBlock unit, TextBlock sub, TextBlock trend, Sparkline graph)> _tiles = new();
    private (ulong idle, ulong kernel, ulong user) _lastTimes = PcSensors.SystemTimes();
    private WidgetShape? _shape;
    private string _mode = "";

    public PcWidget(WidgetInstance instance)
    {
        _instance = instance;
        _refresh.Tick += (_, _) => Refresh();
        Parts = new TextParts(instance);
        _header = Parts.DefineHeader("Mon PC", "pc", Color.FromRgb(0x1F, 0xA8, 0x6B));
        Parts.Define("names", "Noms", new TextDefaults(GlassTheme.MetaSize, FontWeights.SemiBold, 0.7));
        Parts.Define("values", "Valeurs", new TextDefaults(24, FontWeights.Light));
        var root = new DockPanel();
        DockPanel.SetDock(_header, Dock.Top);
        root.Children.Add(_header);
        root.Children.Add(_body);
        View = root;
        Build();
    }

    public FrameworkElement View { get; }
    public TextParts Parts { get; }

    private string Drive => _instance.Options.GetValueOrDefault("drive") is { Length: > 0 } d ? d : @"C:\";

    public void Resume() { _lastTimes = PcSensors.SystemTimes(); Refresh(); _refresh.Start(); }
    public void Pause() => _refresh.Stop();
    public void Dispose() { _refresh.Stop(); _sensors.Dispose(); }
    public void ApplyOptions() { Build(); Refresh(); }

    public void SetShape(WidgetShape shape)
    {
        _shape = shape;
        _header.Visibility = shape.Size == WidgetSizeClass.Compact ? Visibility.Collapsed : Visibility.Visible; // tout petit : les valeurs d'abord
        if (Mode != _mode) { Build(); Refresh(); }
    }

    /// <summary>« auto » : compact si la carte est petite, sinon detaille ; « graphs » : une grande courbe par mesure.</summary>
    private string Mode => (_instance.Options.GetValueOrDefault("mode") ?? "auto") switch
    {
        "compact" => "compact",
        "detailed" => "detailed",
        "graphs" => "graphs",
        _ => _shape is { Size: WidgetSizeClass.Compact } ? "compact" : "detailed",
    };

    private void Build()
    {
        _mode = Mode;
        _tiles.Clear();
        Parts.Forget("names");
        Parts.Forget("values");
        var shown = PcMath.ParseShown(_instance.Options.GetValueOrDefault("shown"));
        var keys = PcMath.AllStats.Where(shown.Contains).ToList();
        if (_mode == "compact")
        {
            var list = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            foreach (var key in keys) list.Children.Add(CompactRow(key));
            _body.Child = new ScrollViewer { Content = list, VerticalScrollBarVisibility = ScrollBarVisibility.Hidden, Focusable = false };
            return;
        }
        if (_mode == "graphs")
        {
            var list = new StackPanel();
            foreach (var key in keys) list.Children.Add(GraphRow(key));
            _body.Child = new ScrollViewer { Content = list, VerticalScrollBarVisibility = ScrollBarVisibility.Hidden, Focusable = false };
            return;
        }
        var columns = _shape is { Size: WidgetSizeClass.Large, Vertical: false } ? 3 : 2;
        var grid = new UniformGrid { Columns = Math.Min(columns, Math.Max(1, keys.Count)), VerticalAlignment = VerticalAlignment.Top };
        foreach (var key in keys) grid.Children.Add(Tile(key));
        _body.Child = new ScrollViewer { Content = grid, VerticalScrollBarVisibility = ScrollBarVisibility.Hidden, Focusable = false };
    }

    private static string Label(string key) => Labels[Array.IndexOf(PcMath.AllStats, key)];

    private (TextBlock value, TextBlock unit, TextBlock sub, TextBlock trend, Sparkline graph) Parts4(string key, double valueScale)
    {
        var value = Parts.Create("values", "—");
        value.FontSize *= valueScale;
        var unit = new TextBlock { FontSize = GlassTheme.SecondarySize, Opacity = 0.6, VerticalAlignment = VerticalAlignment.Bottom, Margin = new Thickness(3, 0, 0, valueScale < 1 ? 1 : 4) };
        var sub = new TextBlock { FontSize = GlassTheme.MetaSize, Opacity = 0.55, TextTrimming = TextTrimming.CharacterEllipsis };
        var trend = new TextBlock { FontSize = GlassTheme.SecondarySize, Opacity = 0.7, VerticalAlignment = VerticalAlignment.Bottom, Margin = new Thickness(6, 0, 0, valueScale < 1 ? 1 : 5) };
        var graph = new Sparkline { Height = 30, Margin = new Thickness(0, 6, 0, 0) };
        var parts = (value, unit, sub, trend, graph);
        _tiles[key] = parts;
        return parts;
    }

    /// <summary>Tuile : nom, grande valeur + unite + tendance, detail (ex. Go libres), mini-graphique.</summary>
    private FrameworkElement Tile(string key)
    {
        var (value, unit, sub, trend, graph) = Parts4(key, 1);
        var name = Parts.Create("names", Label(key).ToUpper(CultureInfo.CurrentCulture));
        if (key == "temp") name.ToolTip = "Approximative (zones thermiques Windows)";
        var line = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 2, 0, 0) };
        line.Children.Add(value); line.Children.Add(unit); line.Children.Add(trend);
        var stack = new StackPanel();
        stack.Children.Add(name); stack.Children.Add(line); stack.Children.Add(sub); stack.Children.Add(graph);
        return new Border
        {
            Child = stack, CornerRadius = new CornerRadius(GlassTheme.InnerRadius), Padding = new Thickness(12, 10, 12, 8), Margin = new Thickness(0, 0, 8, 8),
            Background = new SolidColorBrush(Color.FromArgb(0x14, 0xFF, 0xFF, 0xFF)),
        };
    }

    private FrameworkElement CompactRow(string key)
    {
        var (value, unit, sub, trend, graph) = Parts4(key, 0.62);
        var name = Parts.Create("names", Label(key));
        name.VerticalAlignment = VerticalAlignment.Center;
        var right = new StackPanel { Orientation = Orientation.Horizontal };
        right.Children.Add(value); right.Children.Add(unit); right.Children.Add(trend);
        var row = new DockPanel { Margin = new Thickness(0, 2, 0, 2) };
        DockPanel.SetDock(right, Dock.Right);
        row.Children.Add(right); row.Children.Add(name);
        return row;
    }

    /// <summary>Mode graphiques : une courbe pleine largeur par mesure, valeur a droite.</summary>
    private FrameworkElement GraphRow(string key)
    {
        var (value, unit, sub, trend, graph) = Parts4(key, 0.85);
        graph.Height = 46;
        var name = Parts.Create("names", Label(key).ToUpper(CultureInfo.CurrentCulture));
        var right = new StackPanel { Orientation = Orientation.Horizontal };
        right.Children.Add(value); right.Children.Add(unit); right.Children.Add(trend);
        var top = new DockPanel();
        DockPanel.SetDock(right, Dock.Right);
        top.Children.Add(right);
        var left = new StackPanel { VerticalAlignment = VerticalAlignment.Bottom };
        left.Children.Add(name); left.Children.Add(sub);
        top.Children.Add(left);
        var stack = new StackPanel { Margin = new Thickness(0, 0, 0, 12) };
        stack.Children.Add(top); stack.Children.Add(graph);
        return stack;
    }

    private void Refresh()
    {
        _sensors.Collect();
        if (_tiles.ContainsKey("cpu"))
        {
            var now = PcSensors.SystemTimes();
            var pct = PcMath.CpuPercent(_lastTimes.idle, _lastTimes.kernel, _lastTimes.user, now.idle, now.kernel, now.user);
            _lastTimes = now;
            Show("cpu", pct, $"{pct:0}", "%", "", 100, Level(pct, 60, 85), 4);
        }
        if (_tiles.ContainsKey("ram"))
        {
            var (pct, used, total) = PcSensors.Memory();
            Show("ram", pct, $"{pct:0}", "%", total > 0 ? $"{used:0.0} / {total:0} Go" : "", 100, Level(pct, 70, 88), 3);
        }
        if (_tiles.ContainsKey("gpu"))
        {
            if (_sensors.GpuPercent() is { } g) Show("gpu", g, $"{g:0}", "%", "Utilisation 3D", 100, Level(g, 70, 90), 4);
            else Unavailable("gpu");
        }
        if (_tiles.ContainsKey("temp"))
        {
            if (_sensors.TemperatureC() is { } c) Show("temp", c, $"{c:0}", "°C", "Zones thermiques", 100, Level(c, 70, 85), 2);
            else Unavailable("temp");
        }
        if (_tiles.ContainsKey("disk"))
        {
            var (pct, free) = PcSensors.Disk(Drive);
            Show("disk", pct, $"{pct:0}", "%", $"{Drive.TrimEnd('\\')} · {free:0} Go libres", 100, Level(pct, 80, 92), 1);
        }
        if (_tiles.ContainsKey("net"))
        {
            if (_sensors.Network() is { } n)
            {
                var (v, u) = PcMath.Rate(n.down);
                var (upV, upU) = PcMath.Rate(n.up);
                var history = Push("net", n.down);
                Display("net", v, u, $"↓ réception · ↑ {upV} {upU}", history, Math.Max(100_000, history.Max() * 1.15), WidgetUi.Ok, 0);
            }
            else Unavailable("net");
        }
    }

    private List<double> Push(string key, double sample)
    {
        if (!_history.TryGetValue(key, out var list)) _history[key] = list = new List<double>();
        list.Add(sample);
        if (list.Count > HistoryLength) list.RemoveAt(0);
        return list;
    }

    private void Show(string key, double sample, string value, string unit, string sub, double max, Color color, double trendThreshold) =>
        Display(key, value, unit, sub, Push(key, sample), max, color, trendThreshold);

    private void Display(string key, string value, string unit, string sub, List<double> history, double max, Color color, double trendThreshold)
    {
        var tile = _tiles[key];
        TextParts.SetText(tile.value, value);
        tile.value.Foreground = color == WidgetUi.Ok ? Brushes.White : new SolidColorBrush(color); // seuil depasse : la valeur prend la couleur d'alerte
        tile.unit.Text = unit;
        tile.sub.Text = sub;
        tile.sub.Visibility = sub.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        var trend = trendThreshold > 0 ? PcMath.Trend(history, trendThreshold) : 0;
        tile.trend.Text = trend > 0 ? "▲" : trend < 0 ? "▼" : "";
        tile.trend.ToolTip = trend > 0 ? "En hausse" : trend < 0 ? "En baisse" : null;
        tile.graph.Set(history, max, color);
    }

    private void Unavailable(string key)
    {
        var tile = _tiles[key];
        TextParts.SetText(tile.value, "—");
        tile.value.Foreground = Brushes.White;
        tile.unit.Text = "";
        tile.trend.Text = "";
        tile.sub.Text = "Indisponible sur ce PC";
        tile.sub.Visibility = Visibility.Visible;
        tile.graph.Set(Array.Empty<double>(), 1, Colors.White);
    }

    private static Color Level(double v, double warn, double crit) => v >= crit ? WidgetUi.Crit : v >= warn ? WidgetUi.Warn : WidgetUi.Ok;

    public FrameworkElement? CreateSettingsView()
    {
        var panel = new StackPanel();
        panel.Children.Add(new TextBlock { Text = "Présentation", Foreground = Brushes.Gainsboro, Margin = new Thickness(0, 0, 0, 2) });
        var mode = new ComboBox { Width = 220, HorizontalAlignment = HorizontalAlignment.Left, Margin = new Thickness(0, 0, 0, 10) };
        foreach (var (id, name) in new[] { ("auto", "Automatique (selon la taille)"), ("compact", "Compacte"), ("detailed", "Détaillée (tuiles)"), ("graphs", "Graphiques") })
        {
            var item = new ComboBoxItem { Content = name, Tag = id };
            mode.Items.Add(item);
            if (id == (_instance.Options.GetValueOrDefault("mode") ?? "auto")) mode.SelectedItem = item;
        }
        if (mode.SelectedItem == null) mode.SelectedIndex = 0;
        mode.SelectionChanged += (_, _) => _instance.Options["mode"] = (string)((ComboBoxItem)mode.SelectedItem).Tag;
        panel.Children.Add(mode);
        var shown = PcMath.ParseShown(_instance.Options.GetValueOrDefault("shown")).ToHashSet();
        foreach (var key in PcMath.AllStats)
        {
            var box = new CheckBox { Content = Label(key), IsChecked = shown.Contains(key), Margin = new Thickness(0, 3, 0, 3) };
            box.Click += (_, _) =>
            {
                if (box.IsChecked == true) shown.Add(key); else shown.Remove(key);
                _instance.Options["shown"] = string.Join(",", PcMath.AllStats.Where(shown.Contains));
            };
            panel.Children.Add(box);
        }
        panel.Children.Add(new TextBlock { Text = "Lecteur (ex. C:\\)", Foreground = Brushes.Gainsboro, Margin = new Thickness(0, 8, 0, 2) });
        var drive = new TextBox { Text = Drive, Width = 80, HorizontalAlignment = HorizontalAlignment.Left };
        drive.TextChanged += (_, _) => _instance.Options["drive"] = drive.Text.Trim();
        panel.Children.Add(drive);
        return panel;
    }
}
