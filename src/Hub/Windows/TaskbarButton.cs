using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Threading;
using Hub.Interop;
using Microsoft.Win32;

namespace Hub.Windows;

/// <summary>
/// Petit bouton pose sur la barre des taches, en bas a gauche.
/// Windows n'a pas d'API pour ajouter un vrai bouton : c'est une fenetre outil toujours au-dessus.
/// </summary>
public sealed class TaskbarButton : Window
{
    private const int HotkeyId = 1;
    private const double Size = 32;
    private readonly HubWindow _hub;
    private readonly DispatcherTimer _keepAlive = new() { Interval = TimeSpan.FromSeconds(2) };
    private HwndSource? _source;

    public TaskbarButton(HubWindow hub)
    {
        _hub = hub;
        Width = Size;
        Height = Size;
        WindowStyle = WindowStyle.None;
        AllowsTransparency = true;
        Background = Brushes.Transparent;
        ResizeMode = ResizeMode.NoResize;
        Topmost = true;
        ShowInTaskbar = false;
        ToolTip = "Ouvrir le hub";
        Cursor = Cursors.Hand;
        Content = new Border
        {
            Width = 24, Height = 24, CornerRadius = new CornerRadius(7),
            Background = new SolidColorBrush(Color.FromRgb(0x3F, 0xA9, 0xF5)),
            BorderBrush = new SolidColorBrush(Color.FromArgb(0x99, 0xFF, 0xFF, 0xFF)), BorderThickness = new Thickness(1.5),
        };

        var menu = new ContextMenu();
        var settings = new MenuItem { Header = "Réglages du hub…" };
        settings.Click += (_, _) => { _hub.Open(); _hub.OpenHubSettings(); };
        var quit = new MenuItem { Header = "Quitter" };
        quit.Click += (_, _) => { _hub.Quit(); Application.Current.Shutdown(); };
        menu.Items.Add(settings);
        menu.Items.Add(quit);
        ContextMenu = menu;

        MouseLeftButtonUp += (_, _) => _hub.Toggle();
        _hub.SettingsChanged += () =>
        {
            RegisterHotkey();
            if (!_hub.Settings.ShowTaskbarButton) { _keepAlive.Stop(); Hide(); return; } // plus rien ne tourne pour le bouton
            if (!IsVisible) Show();
            _keepAlive.Start();
            Reposition();
        };
        _hub.TaskbarButtonRect = () => IsVisible ? Native.WindowRectPx(this) : null;
        _keepAlive.Tick += (_, _) => KeepAlive();

        SourceInitialized += (_, _) =>
        {
            Native.MakeToolWindow(this);
            _source = HwndSource.FromHwnd(new WindowInteropHelper(this).Handle);
            _source.AddHook(WndProc);
            RegisterHotkey();
        };
        Loaded += (_, _) => { Reposition(); _keepAlive.Start(); };
    }

    // video, jeu sans bordure… : Windows cache la barre, on cache le bouton aussi
    private void KeepAlive()
    {
        if (_hub.IsVisible || !_hub.Settings.ShowTaskbarButton) return;
        var full = Native.ForegroundWindow() is { } fg && IsFullscreen(fg.rect, fg.monitor, fg.className);
        if (full) { if (IsVisible) Hide(); return; }
        if (!IsVisible) Show();
        Topmost = false;
        Topmost = true;
        Reposition();
    }

    /// <summary>Une fenetre (hors bureau) couvre tout l'ecran : plein ecran.</summary>
    public static bool IsFullscreen(Rect window, Rect monitor, string className) =>
        className is not ("Progman" or "WorkerW" or "Shell_TrayWnd")
        && window.Left <= monitor.Left && window.Top <= monitor.Top
        && window.Right >= monitor.Right && window.Bottom >= monitor.Bottom;

    private void Reposition()
    {
        if (Native.TaskbarRect() is not { } bar) return;
        var scale = VisualTreeHelper.GetDpi(this).DpiScaleX;
        // barre en pixels physiques -> unites WPF
        double left = bar.X / scale, top = bar.Y / scale, height = bar.Height / scale;
        Left = left + WidgetsButtonWidth() + _hub.Settings.ButtonOffsetX;
        Top = top + (height - Size) / 2;
    }

    // le bouton Widgets de Windows 11 occupe le coin gauche quand il est active : on se place juste apres
    private static double WidgetsButtonWidth()
    {
        using var key = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced");
        var widgetsOn = key?.GetValue("TaskbarDa") is not int da || da == 1; // absent = active par defaut
        return widgetsOn ? 160 : 8;
    }

    private void RegisterHotkey()
    {
        if (_source == null) return;
        Native.UnregisterHotKey(_source.Handle, HotkeyId);
        if (ParseHotkey(_hub.Settings.OpenHotkey) is { } hk)
            Native.RegisterHotKey(_source.Handle, HotkeyId, hk.mods | Native.MOD_NOREPEAT, hk.vk);
    }

    /// <summary>"Win+Alt+H" -> modificateurs + touche virtuelle ; null si illisible.</summary>
    public static (uint mods, uint vk)? ParseHotkey(string? text)
    {
        uint mods = 0;
        Key? key = null;
        foreach (var part0 in (text ?? "").Split('+', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries))
        {
            // "1" doit viser la touche 1 (D1), pas la valeur numerique 1 de l'enum Key
            var part = part0.Length == 1 && char.IsDigit(part0[0]) ? "D" + part0 : part0;
            if (part.All(char.IsDigit)) return null;
            switch (part.ToLowerInvariant())
            {
                case "win": mods |= Native.MOD_WIN; break;
                case "alt": mods |= Native.MOD_ALT; break;
                case "ctrl": mods |= Native.MOD_CONTROL; break;
                case "shift": case "maj": mods |= Native.MOD_SHIFT; break;
                default:
                    if (key != null || !Enum.TryParse<Key>(part, true, out var k)) return null;
                    key = k;
                    break;
            }
        }
        return key is { } kk && mods != 0 ? (mods, (uint)KeyInterop.VirtualKeyFromKey(kk)) : null;
    }

    private IntPtr WndProc(IntPtr hwnd, int msg, IntPtr wParam, IntPtr lParam, ref bool handled)
    {
        if (msg == Native.WM_HOTKEY && wParam.ToInt32() == HotkeyId) { _hub.Toggle(); handled = true; }
        else if (msg == (int)Native.WM_TASKBARCREATED) { Topmost = false; Topmost = true; Reposition(); } // explorateur redemarre
        return IntPtr.Zero;
    }
}
