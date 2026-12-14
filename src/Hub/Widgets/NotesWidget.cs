using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Threading;
using Hub.Core;

namespace Hub.Widgets;

public sealed class NotesWidget : IWidget, IWidgetChanged
{
    private readonly WidgetInstance _instance;
    private readonly DispatcherTimer _saveDelay = new() { Interval = TimeSpan.FromSeconds(1) };

    public NotesWidget(WidgetInstance instance)
    {
        _instance = instance;
        var box = new TextBox
        {
            Text = instance.Options.GetValueOrDefault("text") ?? "",
            AcceptsReturn = true, AcceptsTab = true, TextWrapping = TextWrapping.Wrap,
            VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            Background = Brushes.Transparent, BorderThickness = new Thickness(0), Padding = new Thickness(0),
        };
        // une sauvegarde au plus par seconde pendant la frappe
        box.TextChanged += (_, _) => { _instance.Options["text"] = box.Text; _saveDelay.Stop(); _saveDelay.Start(); };
        _saveDelay.Tick += (_, _) => { _saveDelay.Stop(); Changed?.Invoke(); };

        Parts = new TextParts(instance);
        var title = Parts.DefineHeader("Notes", "note", Color.FromRgb(0xF2, 0xB1, 0x1F));
        Parts.Define("text", "Texte", new TextDefaults(14, FontWeights.Normal));
        Parts.Attach("text", box);
        var root = new DockPanel();
        DockPanel.SetDock(title, Dock.Top);
        root.Children.Add(title);
        root.Children.Add(box);
        View = root;
    }

    public event Action? Changed;
    public FrameworkElement View { get; }
    public TextParts Parts { get; }
    public void Resume() { }
    public void Pause()
    {
        // hub ferme pendant la frappe : on sauvegarde tout de suite
        if (_saveDelay.IsEnabled) { _saveDelay.Stop(); Changed?.Invoke(); }
    }
    public FrameworkElement? CreateSettingsView() => null;
    public void ApplyOptions() { }
}
