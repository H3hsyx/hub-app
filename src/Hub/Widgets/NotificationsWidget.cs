using System.Diagnostics;
using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Documents;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Threading;
using Hub.Core;
using Hub.Windows;
using Windows.UI.Notifications;
using Windows.UI.Notifications.Management;

namespace Hub.Widgets;

public sealed record NotificationLine(string App, string Title, string Body, DateTimeOffset Time)
{
    /// <summary>Identifiant Windows de la notification (pour la supprimer) ; 0 = inconnu.</summary>
    public uint Id { get; init; }
}

public sealed record NotificationGroup(string App, IReadOnlyList<NotificationLine> Items, bool Important);

public static class NotificationFormat
{
    public static string Ago(DateTimeOffset now, DateTimeOffset t)
    {
        var d = now - t;
        if (d < TimeSpan.FromMinutes(1)) return "à l'instant";
        if (d < TimeSpan.FromHours(1)) return $"il y a {(int)d.TotalMinutes} min";
        if (d < TimeSpan.FromHours(24)) return $"il y a {(int)d.TotalHours} h";
        if (d < TimeSpan.FromHours(48)) return "hier";
        return $"il y a {(int)d.TotalDays} j";
    }

    public static (string title, string body) Split(IEnumerable<string?> texts)
    {
        var list = texts.Where(t => !string.IsNullOrWhiteSpace(t)).Select(t => t!.Trim()).ToList();
        return list.Count == 0 ? ("Notification", "") : (list[0], string.Join(" ", list.Skip(1)));
    }

    /// <summary>Seulement les notifications d'une appli (option « app ») ; vide = toutes.</summary>
    public static IEnumerable<NotificationLine> Filter(IEnumerable<NotificationLine> lines, string? app) =>
        string.IsNullOrWhiteSpace(app) ? lines : lines.Where(l => string.Equals(l.App, app.Trim(), StringComparison.CurrentCultureIgnoreCase));

    public static int ParseCount(string? s) =>
        int.TryParse(s, NumberStyles.Integer, CultureInfo.InvariantCulture, out var n) && n > 0 ? Math.Min(n, 20) : 5;

    /// <summary>« Discord, Outlook » -> ensemble d'applis importantes (choisies par l'utilisateur).</summary>
    public static HashSet<string> ParseApps(string? s) =>
        new((s ?? "").Split(',', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries), StringComparer.CurrentCultureIgnoreCase);

    /// <summary>Une pile par appli, la plus recente en premier dans chaque pile ; applis importantes d'abord, puis la plus recente.</summary>
    public static List<NotificationGroup> Group(IEnumerable<NotificationLine> lines, ISet<string> important) =>
        lines.GroupBy(l => l.App, StringComparer.CurrentCultureIgnoreCase)
             .Select(g => new NotificationGroup(g.Key, g.OrderByDescending(l => l.Time).ToList(), important.Contains(g.Key)))
             .OrderByDescending(g => g.Important).ThenByDescending(g => g.Items[0].Time)
             .ToList();
}

/// <summary>
/// Centre d'activite : notifications Windows regroupees par appli en piles depliables, compteur, tout effacer,
/// suppression une par une, filtre par appli, applis importantes. Lues seulement hub ouvert (puis toutes les 5 s).
/// </summary>
public sealed class NotificationsWidget : IWidget
{
    private static readonly Color Orange = Color.FromRgb(0xF0, 0x7A, 0x22);
    private readonly WidgetInstance _instance;
    private readonly StackPanel _list = new();
    private readonly WrapPanel _chips = new() { Margin = new Thickness(0, 0, 0, 10) };
    private readonly DispatcherTimer _poll = new() { Interval = TimeSpan.FromSeconds(5) };
    private readonly TextBlock _title;
    private readonly Border _tile, _count;
    private readonly Brush _bellBackground;
    private readonly UIElement _bellIcon;
    private readonly Button _openApp, _clearAll;
    private readonly HashSet<string> _seenApps = new(StringComparer.CurrentCultureIgnoreCase);
    private readonly HashSet<string> _expanded = new(StringComparer.CurrentCultureIgnoreCase);
    private readonly HashSet<uint> _known = new();
    private List<NotificationLine> _all = new();
    private string? _chipFilter;
    private string _signature = "";
    private string _iconFor = "";
    private bool _open, _loading;
    private string AppFilter => (_instance.Options.GetValueOrDefault("app") ?? "").Trim();
    private HashSet<string> Important => NotificationFormat.ParseApps(_instance.Options.GetValueOrDefault("important"));

    public NotificationsWidget(WidgetInstance instance)
    {
        _instance = instance;
        _poll.Tick += async (_, _) => await LoadAsync();
        var root = new DockPanel();
        Parts = new TextParts(instance);
        var header = Parts.DefineHeader(AppFilter.Length > 0 ? AppFilter : "Notifications", "bell", Orange, out var title, out _tile);
        _title = title;
        Parts.Define("meta", "Application et heure", new TextDefaults(GlassTheme.MetaSize, FontWeights.Normal, 0.6));
        Parts.Define("head", "Titre de la notification", new TextDefaults(13, FontWeights.SemiBold));
        Parts.Define("body", "Texte", new TextDefaults(GlassTheme.SecondarySize, FontWeights.Normal, 0.85));
        _bellBackground = _tile.Background;
        _bellIcon = _tile.Child;

        // compteur a cote du titre, « Tout effacer » a droite
        _count = new Border
        {
            CornerRadius = new CornerRadius(9), Padding = new Thickness(7, 0, 7, 1), Margin = new Thickness(8, 0, 0, 10), VerticalAlignment = VerticalAlignment.Center,
            Background = new SolidColorBrush(Color.FromArgb(0x40, Orange.R, Orange.G, Orange.B)), Visibility = Visibility.Collapsed,
        };
        _clearAll = TextButton("Tout effacer", ClearAll);
        _clearAll.Margin = new Thickness(0, 0, 0, 10);
        var top = new DockPanel();
        DockPanel.SetDock(_clearAll, Dock.Right);
        top.Children.Add(_clearAll);
        var titleRow = new StackPanel { Orientation = Orientation.Horizontal };
        titleRow.Children.Add(header);
        titleRow.Children.Add(_count);
        top.Children.Add(titleRow);
        DockPanel.SetDock(top, Dock.Top);
        root.Children.Add(top);
        DockPanel.SetDock(_chips, Dock.Top);
        root.Children.Add(_chips);
        // filtre sur une appli : bouton pour l'ouvrir (ex. « Ouvrir Discord »)
        _openApp = new Button { HorizontalAlignment = HorizontalAlignment.Left, Margin = new Thickness(0, 6, 0, 0), Padding = new Thickness(10, 4, 10, 4) };
        _openApp.Click += (_, _) => OpenFilteredApp();
        DockPanel.SetDock(_openApp, Dock.Bottom);
        root.Children.Add(_openApp);
        root.Children.Add(new ScrollViewer { Content = _list, VerticalScrollBarVisibility = ScrollBarVisibility.Hidden, Focusable = false });
        View = root;
        UpdateAppButton();
    }

    public FrameworkElement View { get; }
    public TextParts Parts { get; }

    private void UpdateAppButton()
    {
        _openApp.Content = $"Ouvrir {AppFilter}";
        _openApp.Visibility = AppFilter.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        TextParts.SetText(_title, AppFilter.Length > 0 ? AppFilter : "Notifications");
        if (_iconFor == AppFilter) return; // icone deja trouvee pour cette appli
        _iconFor = AppFilter;
        // filtre sur une appli : son vrai logo (ex. Discord) remplace la cloche de l'en-tete
        var icon = AppFilter.Length > 0 && FindApp(AppFilter) is { } app ? ShellApps.Icon(app.Id, 44) : null;
        _tile.Background = icon != null ? Brushes.Transparent : _bellBackground;
        _tile.Child = icon != null ? new Image { Source = icon, Width = 22, Height = 22 } : _bellIcon;
    }

    // logos gardes par nom d'appli : la liste des applis n'est relue qu'une fois, pas toutes les 5 s
    private readonly Dictionary<string, ImageSource?> _appIcons = new(StringComparer.CurrentCultureIgnoreCase);
    private List<AppEntry>? _installed;

    private ImageSource? AppIcon(string appName)
    {
        if (_appIcons.TryGetValue(appName, out var icon)) return icon;
        icon = FindApp(appName) is { } app ? ShellApps.Icon(app.Id, 96) : null;
        _appIcons[appName] = icon;
        return icon;
    }

    private AppEntry? FindApp(string name)
    {
        var all = _installed ??= ShellApps.AllInstalled(); // une seule lecture de la liste des applis
        return all.FirstOrDefault(a => a.Name.Equals(name, StringComparison.CurrentCultureIgnoreCase))
            ?? all.FirstOrDefault(a => a.Name.Contains(name, StringComparison.CurrentCultureIgnoreCase));
    }

    private void OpenFilteredApp()
    {
        var app = FindApp(AppFilter);
        if (app != null && ShellApps.Launch(app.Id)) (Window.GetWindow(View) as Hub.Windows.HubWindow)?.CloseHub();
        else _openApp.ToolTip = "Application introuvable";
    }

    public async void Resume()
    {
        _open = true;
        _poll.Start();
        await LoadAsync();
    }

    public void Pause()
    {
        _open = false;
        _poll.Stop();
    }

    public async void ApplyOptions()
    {
        UpdateAppButton();
        _signature = ""; // reglages changes : on redessine meme sans nouvelle notification
        await LoadAsync();
    }

    public FrameworkElement? CreateSettingsView()
    {
        var panel = new StackPanel { Width = 340 };
        panel.Children.Add(new TextBlock { Text = "Nombre de notifications affichées (1 à 20)", Foreground = Brushes.Gainsboro });
        var box = new TextBox { Text = NotificationFormat.ParseCount(_instance.Options.GetValueOrDefault("count")).ToString(CultureInfo.InvariantCulture), Width = 60, HorizontalAlignment = HorizontalAlignment.Left };
        box.TextChanged += (_, _) => _instance.Options["count"] = box.Text.Trim();
        panel.Children.Add(box);

        panel.Children.Add(new TextBlock { Text = "Seulement cette appli (vide = toutes)", Foreground = Brushes.Gainsboro, Margin = new Thickness(0, 10, 0, 2) });
        var app = new TextBox { Text = AppFilter, Width = 200, HorizontalAlignment = HorizontalAlignment.Left };
        app.TextChanged += (_, _) => _instance.Options["app"] = app.Text.Trim();
        panel.Children.Add(app);
        // applis qui ont deja envoye des notifications : un clic pour les choisir
        var chips = new WrapPanel { Margin = new Thickness(0, 6, 0, 0) };
        foreach (var name in _seenApps.Order(StringComparer.CurrentCultureIgnoreCase))
        {
            var chip = new Button { Content = name, Padding = new Thickness(8, 3, 8, 3), Margin = new Thickness(0, 0, 4, 4) };
            chip.Click += (_, _) => app.Text = name;
            chips.Children.Add(chip);
        }
        panel.Children.Add(chips);

        // applis importantes : affichees en premier avec une marque orange (Windows ne dit pas ce qui est important)
        panel.Children.Add(new TextBlock { Text = "Applis importantes (en premier, marquées en orange)", Foreground = Brushes.Gainsboro, Margin = new Thickness(0, 12, 0, 4), TextWrapping = TextWrapping.Wrap });
        var important = Important;
        var boxes = new WrapPanel();
        foreach (var name in _seenApps.Union(important, StringComparer.CurrentCultureIgnoreCase).Order(StringComparer.CurrentCultureIgnoreCase))
        {
            var check = new CheckBox { Content = name, IsChecked = important.Contains(name), Margin = new Thickness(0, 0, 12, 6) };
            check.Click += (_, _) =>
            {
                if (check.IsChecked == true) important.Add(name); else important.Remove(name);
                _instance.Options["important"] = string.Join(", ", important.Order(StringComparer.CurrentCultureIgnoreCase));
            };
            boxes.Children.Add(check);
        }
        if (boxes.Children.Count == 0) boxes.Children.Add(new TextBlock { Text = "Les applis apparaîtront ici après leurs premières notifications.", Foreground = Brushes.Gray, TextWrapping = TextWrapping.Wrap });
        panel.Children.Add(boxes);
        return panel;
    }

    private async Task LoadAsync()
    {
        if (_loading || !_open) return;
        _loading = true;
        try
        {
            var listener = UserNotificationListener.Current;
            if (listener.GetAccessStatus() != UserNotificationListenerAccessStatus.Allowed &&
                await listener.RequestAccessAsync() != UserNotificationListenerAccessStatus.Allowed)
            {
                ShowNoAccess();
                return;
            }
            var raw = await listener.GetNotificationsAsync(NotificationKinds.Toast);
            if (!_open) return; // hub ferme pendant la lecture
            _all = raw.OrderByDescending(n => n.CreationTime).Select(ToLine).ToList();
            foreach (var l in _all) _seenApps.Add(l.App);
            Render(force: false);
        }
        catch (Exception) { ShowNoAccess(); } // acces impossible sur ce Windows, service indisponible…
        finally { _loading = false; }
    }

    private static NotificationLine ToLine(UserNotification n)
    {
        string app;
        try { app = n.AppInfo?.DisplayInfo?.DisplayName ?? ""; } catch (Exception) { app = ""; }
        IEnumerable<string?> texts;
        try
        {
            texts = n.Notification?.Visual?.GetBinding(KnownNotificationBindings.ToastGeneric)?.GetTextElements().Select(t => t.Text).ToList() // lu ici, dans le try : une notification abimee ne gache pas toute la liste
                    ?? Enumerable.Empty<string?>();
        }
        catch (Exception) { texts = Enumerable.Empty<string?>(); }
        var (title, body) = NotificationFormat.Split(texts);
        return new NotificationLine(string.IsNullOrWhiteSpace(app) ? "Application" : app, title, body, n.CreationTime) { Id = n.Id };
    }

    // ---------- affichage ----------

    private void Render(bool force)
    {
        var lines = NotificationFormat.Filter(_all, AppFilter.Length > 0 ? AppFilter : _chipFilter)
                       .Take(NotificationFormat.ParseCount(_instance.Options.GetValueOrDefault("count"))).ToList();
        // toutes les 5 s : on ne redessine que si quelque chose a change (pas de clignotement, pas de travail inutile)
        var signature = string.Join(",", lines.Select(l => l.Id)) + "|" + _chipFilter + "|" + string.Join(",", _expanded) + "|" + DateTime.Now.ToString("HHmm", CultureInfo.InvariantCulture);
        if (!force && signature == _signature) return;
        _signature = signature;

        _list.Children.Clear();
        foreach (var p in new[] { "meta", "head", "body" }) Parts.Forget(p);
        var total = NotificationFormat.Filter(_all, AppFilter).Count();
        _count.Child = new TextBlock { Text = total.ToString(CultureInfo.CurrentCulture), FontSize = GlassTheme.MetaSize, FontWeight = FontWeights.SemiBold, Foreground = new SolidColorBrush(Color.FromRgb(0xFF, 0xC0, 0x8A)) };
        _count.Visibility = total > 0 ? Visibility.Visible : Visibility.Collapsed;
        _clearAll.Visibility = total > 0 ? Visibility.Visible : Visibility.Collapsed;
        BuildChips();

        if (lines.Count == 0)
        {
            _list.Children.Add(WidgetUi.EmptyState("bell", "Tout est calme", "Aucune notification pour l'instant"));
            _known.Clear();
            return;
        }
        var now = DateTimeOffset.Now;
        var firstLoad = _known.Count == 0;
        foreach (var group in NotificationFormat.Group(lines, Important)) _list.Children.Add(Stack(group, now, firstLoad));
        _known.Clear();
        foreach (var l in _all) _known.Add(l.Id);
    }

    /// <summary>Filtre rapide : « Toutes » + une puce par appli (logo et nombre), si plusieurs applis.</summary>
    private void BuildChips()
    {
        _chips.Children.Clear();
        var apps = _all.GroupBy(l => l.App, StringComparer.CurrentCultureIgnoreCase).Select(g => (app: g.Key, count: g.Count())).ToList();
        _chips.Visibility = AppFilter.Length == 0 && apps.Count > 1 ? Visibility.Visible : Visibility.Collapsed;
        if (_chips.Visibility != Visibility.Visible) return;
        if (_chipFilter != null && apps.All(a => !a.app.Equals(_chipFilter, StringComparison.CurrentCultureIgnoreCase))) _chipFilter = null;
        _chips.Children.Add(Chip(null, "Toutes", _all.Count));
        foreach (var (app, count) in apps) _chips.Children.Add(Chip(app, app, count));
    }

    private Border Chip(string? app, string label, int count)
    {
        var selected = string.Equals(_chipFilter, app, StringComparison.CurrentCultureIgnoreCase);
        var row = new StackPanel { Orientation = Orientation.Horizontal };
        if (app != null && AppIcon(app) is { } icon) row.Children.Add(new Image { Source = icon, Width = 16, Height = 16, Margin = new Thickness(0, 0, 6, 0) });
        row.Children.Add(new TextBlock { Text = $"{label}  {count}", FontSize = GlassTheme.SecondarySize, FontWeight = selected ? FontWeights.SemiBold : FontWeights.Normal, VerticalAlignment = VerticalAlignment.Center });
        var chip = new Border
        {
            Child = row, CornerRadius = new CornerRadius(14), Padding = new Thickness(10, 5, 12, 5), Margin = new Thickness(0, 0, 6, 6), Cursor = Cursors.Hand, MinHeight = 30,
            Background = new SolidColorBrush(selected ? Color.FromArgb(0xE6, 0xFF, 0xFF, 0xFF) : Color.FromArgb(0x1F, 0xFF, 0xFF, 0xFF)),
        };
        TextElement.SetForeground(chip, selected ? new SolidColorBrush(Color.FromRgb(0x14, 0x14, 0x18)) : Brushes.White);
        chip.PreviewMouseLeftButtonDown += (_, e) => { e.Handled = true; _chipFilter = app; Render(force: true); };
        return chip;
    }

    /// <summary>
    /// Pile d'une appli : la plus recente devant, les autres devinees derriere (deux bords decales).
    /// Un clic deplie la pile ; chaque notification a son bouton de suppression.
    /// </summary>
    private FrameworkElement Stack(NotificationGroup group, DateTimeOffset now, bool firstLoad)
    {
        var expanded = group.Items.Count > 1 && _expanded.Contains(group.App);
        var card = new Border
        {
            CornerRadius = new CornerRadius(GlassTheme.InnerRadius + 2), Padding = new Thickness(12, 10, 10, 10),
            Background = new SolidColorBrush(group.Important ? Color.FromArgb(0x26, Orange.R, Orange.G, Orange.B) : Color.FromArgb(0x14, 0xFF, 0xFF, 0xFF)),
            BorderBrush = new SolidColorBrush(group.Important ? Color.FromArgb(0x66, Orange.R, Orange.G, Orange.B) : Color.FromArgb(0x1F, 0xFF, 0xFF, 0xFF)),
            BorderThickness = new Thickness(1),
        };
        var content = new StackPanel();
        content.Children.Add(GroupHeader(group, now, expanded));
        var shown = expanded ? group.Items : group.Items.Take(1).ToList();
        foreach (var line in shown) content.Children.Add(Item(line, now, firstLoad));
        if (!expanded && group.Items.Count > 1)
        {
            var more = Parts.Create("meta", group.Items.Count == 2 ? "+1 autre notification" : $"+{group.Items.Count - 1} autres notifications");
            more.Margin = new Thickness(34, 4, 0, 0);
            content.Children.Add(more);
        }
        card.Child = content;
        if (group.Items.Count > 1)
        {
            card.Cursor = Cursors.Hand;
            card.ToolTip = expanded ? "Cliquer pour regrouper" : "Cliquer pour tout voir";
            // a l'appui : les petits boutons × (qui reagissent avant, en Preview) ne deplient pas la pile en meme temps
            card.MouseLeftButtonDown += (_, e) =>
            {
                e.Handled = true;
                if (!_expanded.Remove(group.App)) _expanded.Add(group.App);
                Render(force: true);
            };
        }

        var holder = new Grid { Margin = new Thickness(0, 0, 0, group.Items.Count > 1 && !expanded ? 16 : 10) };
        if (group.Items.Count > 1 && !expanded)
        {
            // bords des notifications suivantes, legerement en retrait sous la carte : on voit que c'est une pile
            for (var i = Math.Min(2, group.Items.Count - 1); i >= 1; i--)
                holder.Children.Add(new Border
                {
                    // seulement le bas depasse : la carte est translucide, un bord dessous se verrait a travers
                    CornerRadius = card.CornerRadius, Margin = new Thickness(10 * i, 0, 10 * i, -6 * i), Height = 18, VerticalAlignment = VerticalAlignment.Bottom,
                    Background = new SolidColorBrush(Color.FromArgb((byte)(0x14 - i * 4), 0xFF, 0xFF, 0xFF)),
                    BorderBrush = new SolidColorBrush(Color.FromArgb(0x16, 0xFF, 0xFF, 0xFF)), BorderThickness = new Thickness(1),
                });
        }
        holder.Children.Add(card);
        return holder;
    }

    private FrameworkElement GroupHeader(NotificationGroup group, DateTimeOffset now, bool expanded)
    {
        var logo = new Border { Width = 24, Height = 24, CornerRadius = new CornerRadius(6), Margin = new Thickness(0, 0, 10, 0), VerticalAlignment = VerticalAlignment.Center };
        if (AppIcon(group.App) is { } icon)
        {
            var image = new Image { Source = icon, Width = 24, Height = 24 };
            RenderOptions.SetBitmapScalingMode(image, BitmapScalingMode.HighQuality);
            logo.Child = image;
        }
        else
        {
            logo.Background = new SolidColorBrush(Color.FromArgb(0x30, 0xFF, 0xFF, 0xFF));
            logo.Child = Icons.Shape("bell", 13, Brushes.White);
        }
        var name = new TextBlock { Text = group.App, FontSize = GlassTheme.SecondarySize, FontWeight = FontWeights.SemiBold, VerticalAlignment = VerticalAlignment.Center };
        var when = Parts.Create("meta", group.Items.Count > 1 ? $"{group.Items.Count} · {NotificationFormat.Ago(now, group.Items[0].Time)}" : NotificationFormat.Ago(now, group.Items[0].Time));
        when.VerticalAlignment = VerticalAlignment.Center;
        when.Margin = new Thickness(8, 0, 0, 0);
        var clear = SmallClose(group.Items.Count > 1 ? "Effacer les notifications de " + group.App : "Effacer", () => Remove(group.Items));
        var row = new DockPanel { Margin = new Thickness(0, 0, 0, 6) };
        DockPanel.SetDock(logo, Dock.Left);
        DockPanel.SetDock(clear, Dock.Right);
        row.Children.Add(logo);
        row.Children.Add(clear);
        if (group.Items.Count > 1)
        {
            var chevron = Icons.Shape(expanded ? "chevronLeft" : "chevronRight", 11, new SolidColorBrush(Color.FromArgb(0x99, 0xFF, 0xFF, 0xFF)));
            chevron.RenderTransformOrigin = new Point(0.5, 0.5);
            chevron.RenderTransform = new RotateTransform(90); // fleche vers le bas (replie) ou le haut (deplie)
            chevron.Margin = new Thickness(0, 0, 6, 0);
            chevron.VerticalAlignment = VerticalAlignment.Center;
            DockPanel.SetDock(chevron, Dock.Right);
            row.Children.Add(chevron);
        }
        var texts = new StackPanel { Orientation = Orientation.Horizontal };
        texts.Children.Add(name);
        texts.Children.Add(when);
        if (group.Important)
            texts.Children.Add(new Border
            {
                CornerRadius = new CornerRadius(5), Padding = new Thickness(5, 0, 5, 1), Margin = new Thickness(8, 0, 0, 0), VerticalAlignment = VerticalAlignment.Center,
                Background = new SolidColorBrush(Orange), Child = new TextBlock { Text = "Important", FontSize = 9.5, FontWeight = FontWeights.SemiBold, Foreground = Brushes.White },
            });
        row.Children.Add(texts);
        return row;
    }

    private FrameworkElement Item(NotificationLine line, DateTimeOffset now, bool firstLoad)
    {
        var texts = new StackPanel { Margin = new Thickness(34, 0, 0, 0) };
        var head = Parts.Create("head", line.Title);
        head.TextTrimming = TextTrimming.CharacterEllipsis;
        texts.Children.Add(head);
        if (line.Body.Length > 0)
        {
            var body = Parts.Create("body", line.Body);
            body.TextWrapping = TextWrapping.Wrap;
            body.TextTrimming = TextTrimming.CharacterEllipsis;
            body.MaxHeight = body.FontSize * 2.8; // 2 lignes
            texts.Children.Add(body);
        }
        var item = new Grid { Margin = new Thickness(0, 2, 0, 4), Background = Brushes.Transparent };
        item.Children.Add(texts);
        // nouvelle notification depuis la derniere lecture : elle apparait en fondu
        if (!firstLoad && !_known.Contains(line.Id) && GlassTheme.Animations)
            item.BeginAnimation(UIElement.OpacityProperty, new DoubleAnimation(0, 1, TimeSpan.FromMilliseconds(320)));
        return item;
    }

    // ---------- suppression ----------

    private void ClearAll() => Remove(NotificationFormat.Filter(_all, AppFilter).ToList());

    /// <summary>Supprime du centre de notifications de Windows (comme le bouton de Windows), avec un fondu.</summary>
    private void Remove(IReadOnlyCollection<NotificationLine> lines)
    {
        try
        {
            var listener = UserNotificationListener.Current;
            if (AppFilter.Length == 0 && _chipFilter == null && lines.Count == _all.Count) listener.ClearNotifications();
            else foreach (var l in lines.Where(l => l.Id != 0)) listener.RemoveNotification(l.Id);
        }
        catch (Exception) { } // acces retire entre-temps : la prochaine lecture affichera l'etat reel
        var ids = lines.Select(l => l.Id).ToHashSet();
        _all.RemoveAll(l => ids.Contains(l.Id));
        if (!GlassTheme.Animations) { Render(force: true); return; }
        var fade = new DoubleAnimation(0.3, TimeSpan.FromMilliseconds(160));
        fade.Completed += (_, _) => { _list.BeginAnimation(UIElement.OpacityProperty, null); Render(force: true); };
        _list.BeginAnimation(UIElement.OpacityProperty, fade);
    }

    private static Button SmallClose(string tooltip, Action click)
    {
        var b = new Button
        {
            Width = 22, Height = 22, ToolTip = tooltip, Cursor = Cursors.Hand, Focusable = false, VerticalAlignment = VerticalAlignment.Center,
            Content = Icons.Shape("close", 9, new SolidColorBrush(Color.FromArgb(0xB0, 0xFF, 0xFF, 0xFF))), Template = RoundTemplate(),
        };
        b.PreviewMouseLeftButtonDown += (_, e) => { e.Handled = true; click(); };
        return b;
    }

    private static Button TextButton(string text, Action click)
    {
        var b = new Button
        {
            Content = new TextBlock { Text = text, FontSize = GlassTheme.SecondarySize, Opacity = 0.8 }, Padding = new Thickness(10, 3, 10, 4),
            Cursor = Cursors.Hand, Focusable = false, VerticalAlignment = VerticalAlignment.Center, Template = RoundTemplate(),
        };
        b.PreviewMouseLeftButtonDown += (_, e) => { e.Handled = true; click(); };
        return b;
    }

    private static ControlTemplate RoundTemplate()
    {
        var pill = new FrameworkElementFactory(typeof(Border));
        pill.SetValue(Border.BackgroundProperty, new SolidColorBrush(Color.FromArgb(0x1F, 0xFF, 0xFF, 0xFF)));
        pill.SetValue(Border.CornerRadiusProperty, new CornerRadius(11));
        pill.SetValue(Border.PaddingProperty, new TemplateBindingExtension(Control.PaddingProperty));
        var content = new FrameworkElementFactory(typeof(ContentPresenter));
        content.SetValue(FrameworkElement.HorizontalAlignmentProperty, HorizontalAlignment.Center);
        content.SetValue(FrameworkElement.VerticalAlignmentProperty, VerticalAlignment.Center);
        pill.AppendChild(content);
        return new ControlTemplate(typeof(Button)) { VisualTree = pill };
    }

    private void ShowNoAccess()
    {
        _list.Children.Clear();
        _chips.Visibility = Visibility.Collapsed;
        _count.Visibility = _clearAll.Visibility = Visibility.Collapsed;
        _list.Children.Add(WidgetUi.EmptyState("lock", "Accès aux notifications refusé", "Autorise-le dans les paramètres de Windows"));
        var open = new Button { Content = "Ouvrir les paramètres", HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(0, 4, 0, 0), Padding = new Thickness(10, 4, 10, 4) };
        open.Click += (_, _) =>
        {
            try { Process.Start(new ProcessStartInfo("ms-settings:privacy-notifications") { UseShellExecute = true })?.Dispose(); }
            catch (Exception) { }
        };
        _list.Children.Add(open);
    }
}
