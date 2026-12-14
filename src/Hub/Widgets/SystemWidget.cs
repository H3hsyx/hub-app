using System.Diagnostics;
using System.Globalization;
using System.Net.NetworkInformation;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;
using System.Windows.Threading;
using Hub.Core;

namespace Hub.Widgets;

public static class SystemMath
{
    private static readonly CultureInfo Fr = CultureInfo.GetCultureInfo("fr-FR");

    public static string Rate(double bytesPerSecond) => bytesPerSecond switch
    {
        >= 1024 * 1024 => (bytesPerSecond / 1024 / 1024).ToString("0.#", Fr) + " Mo/s",
        >= 1024 => (bytesPerSecond / 1024).ToString("0", Fr) + " Ko/s",
        > 0 => bytesPerSecond.ToString("0", Fr) + " o/s",
        _ => "0 o/s",
    };

    /// <summary>Octets par seconde entre deux releves ; 0 si le compteur est reparti a zero (carte reconnectee).</summary>
    public static double PerSecond(long before, long after, TimeSpan elapsed) =>
        elapsed <= TimeSpan.Zero || after < before ? 0 : (after - before) / elapsed.TotalSeconds;

    /// <summary>Octets recus et envoyes, toutes cartes reseau actives (hors boucle locale).</summary>
    public static (long received, long sent) NetworkTotals()
    {
        long r = 0, s = 0;
        try
        {
            foreach (var n in NetworkInterface.GetAllNetworkInterfaces())
            {
                if (n.OperationalStatus != OperationalStatus.Up || n.NetworkInterfaceType is NetworkInterfaceType.Loopback or NetworkInterfaceType.Tunnel) continue;
                var st = n.GetIPStatistics();
                r += st.BytesReceived;
                s += st.BytesSent;
            }
        }
        catch (NetworkInformationException) { }
        return (r, s);
    }
}

/// <summary>Volume de la sortie audio par defaut (Core Audio de Windows). Toute erreur -> valeurs nulles, jamais d'exception.</summary>
public sealed class AudioEndpoint : IDisposable
{
    private IAudioEndpointVolume? _volume;
    private IAudioMeterInformation? _meter;
    private Guid _context = Guid.NewGuid();

    public AudioEndpoint(bool withMeter = false)
    {
        IMMDeviceEnumerator? enumerator = null;
        IMMDevice? device = null;
        try
        {
            enumerator = (IMMDeviceEnumerator)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("BCDE0395-E52F-467C-8E3D-C4579291692E"))!)!;
            if (enumerator.GetDefaultAudioEndpoint(0 /* sortie */, 1 /* multimedia */, out device) != 0) return;
            var iid = typeof(IAudioEndpointVolume).GUID;
            if (device.Activate(ref iid, 23 /* CLSCTX_ALL */, IntPtr.Zero, out var obj) == 0) _volume = (IAudioEndpointVolume)obj;
            DeviceName = FriendlyName(device);
            if (withMeter)
            {
                iid = typeof(IAudioMeterInformation).GUID;
                if (device.Activate(ref iid, 23, IntPtr.Zero, out var meter) == 0) _meter = (IAudioMeterInformation)meter;
            }
        }
        catch (Exception e) when (e is COMException or InvalidCastException) { _volume = null; }
        finally
        {
            if (device != null) Marshal.ReleaseComObject(device);
            if (enumerator != null) Marshal.ReleaseComObject(enumerator);
        }
    }

    public string DeviceName { get; } = "";

    public float? PeakLevel
    {
        get { try { return _meter != null && _meter.GetPeakValue(out var peak) == 0 ? peak : null; } catch (COMException) { return null; } }
    }

    /// <summary>Volume 0–1 ; null si aucune sortie audio.</summary>
    public float? Volume
    {
        get { try { return _volume != null && _volume.GetMasterVolumeLevelScalar(out var v) == 0 ? v : null; } catch (COMException) { return null; } }
        set { try { if (_volume != null && value is { } v) _volume.SetMasterVolumeLevelScalar(Math.Clamp(v, 0, 1), ref _context); } catch (COMException) { } }
    }

    public bool Muted
    {
        get { try { return _volume != null && _volume.GetMute(out var m) == 0 && m; } catch (COMException) { return false; } }
        set { try { _volume?.SetMute(value, ref _context); } catch (COMException) { } }
    }

    public void Dispose()
    {
        if (_volume != null) Marshal.ReleaseComObject(_volume);
        _volume = null;
        if (_meter != null) Marshal.ReleaseComObject(_meter);
        _meter = null;
    }

    private static string FriendlyName(IMMDevice device)
    {
        try
        {
            if (device.OpenPropertyStore(0 /* lecture */, out var store) != 0) return "";
            var key = new PROPERTYKEY { fmtid = new Guid("A45C254E-DF1C-4EFD-8020-67D146A850E0"), pid = 14 }; // PKEY_Device_FriendlyName
            var pv = new PROPVARIANT();
            try { return store.GetValue(ref key, ref pv) == 0 && pv.vt == 31 /* VT_LPWSTR */ ? Marshal.PtrToStringUni(pv.ptr) ?? "" : ""; }
            finally { PropVariantClear(ref pv); Marshal.ReleaseComObject(store); }
        }
        catch (COMException) { return ""; }
    }

    [StructLayout(LayoutKind.Sequential)] private struct PROPERTYKEY { public Guid fmtid; public int pid; }
    [StructLayout(LayoutKind.Explicit, Size = 24)] private struct PROPVARIANT { [FieldOffset(0)] public ushort vt; [FieldOffset(8)] public IntPtr ptr; }
    [DllImport("ole32.dll")] private static extern int PropVariantClear(ref PROPVARIANT pv);

    [ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IMMDeviceEnumerator
    {
        [PreserveSig] int EnumAudioEndpoints(int dataFlow, int stateMask, out IntPtr devices);
        [PreserveSig] int GetDefaultAudioEndpoint(int dataFlow, int role, out IMMDevice device);
    }

    [ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IMMDevice
    {
        [PreserveSig] int Activate(ref Guid iid, int clsCtx, IntPtr activationParams, [MarshalAs(UnmanagedType.IUnknown)] out object iface);
        [PreserveSig] int OpenPropertyStore(int access, out IPropertyStore store);
    }

    [ComImport, Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IPropertyStore
    {
        [PreserveSig] int GetCount(out int count);
        [PreserveSig] int GetAt(int index, out PROPERTYKEY key);
        [PreserveSig] int GetValue(ref PROPERTYKEY key, ref PROPVARIANT value);
    }

    [ComImport, Guid("5CDF2C82-841E-4546-9722-0CF74078229A"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IAudioEndpointVolume
    {
        [PreserveSig] int RegisterControlChangeNotify(IntPtr notify);
        [PreserveSig] int UnregisterControlChangeNotify(IntPtr notify);
        [PreserveSig] int GetChannelCount(out int count);
        [PreserveSig] int SetMasterVolumeLevel(float levelDb, ref Guid context);
        [PreserveSig] int SetMasterVolumeLevelScalar(float level, ref Guid context);
        [PreserveSig] int GetMasterVolumeLevel(out float levelDb);
        [PreserveSig] int GetMasterVolumeLevelScalar(out float level);
        [PreserveSig] int SetChannelVolumeLevel(int channel, float levelDb, ref Guid context);
        [PreserveSig] int SetChannelVolumeLevelScalar(int channel, float level, ref Guid context);
        [PreserveSig] int GetChannelVolumeLevel(int channel, out float levelDb);
        [PreserveSig] int GetChannelVolumeLevelScalar(int channel, out float level);
        [PreserveSig] int SetMute([MarshalAs(UnmanagedType.Bool)] bool mute, ref Guid context);
        [PreserveSig] int GetMute([MarshalAs(UnmanagedType.Bool)] out bool mute);
    }

    [ComImport, Guid("C02216F6-8C67-4B5B-9D00-D008E73E0064"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IAudioMeterInformation
    {
        [PreserveSig] int GetPeakValue(out float peak);
    }
}

/// <summary>Volume, sortie audio, debit Internet, et boutons verrouiller / veille / capture d'ecran.</summary>
public sealed class SystemWidget : IWidget, IDisposable
{
    private readonly WidgetInstance _instance;
    private AudioEndpoint _audio = new();
    private readonly Slider _volume = new() { Minimum = 0, Maximum = 100 };
    private readonly TextBlock _volumeValue, _device, _down, _up;
    private readonly Button _mute;
    private readonly DispatcherTimer _tick = new() { Interval = TimeSpan.FromSeconds(1) };
    private (long r, long s) _lastNet;
    private DateTime _lastNetAt;
    private bool _updating;

    public SystemWidget(WidgetInstance instance)
    {
        _instance = instance;
        Parts = new TextParts(instance);
        var title = Parts.DefineHeader("Système", "volume", Color.FromRgb(0x6B, 0x5B, 0xE6));
        Parts.Define("labels", "Libellés", new TextDefaults(12, FontWeights.Normal, 0.8));
        Parts.Define("values", "Valeurs", new TextDefaults(12, FontWeights.SemiBold));
        _volumeValue = Parts.Create("values");
        _device = Parts.Create("labels");
        _down = Parts.Create("values");
        _up = Parts.Create("values");

        _mute = WidgetUi.IconButton("volume", "Couper / remettre le son", () => { _audio.Muted = !_audio.Muted; Refresh(); });
        _volume.ValueChanged += (_, _) => { if (!_updating) _audio.Volume = (float)(_volume.Value / 100); };
        _tick.Tick += (_, _) => Refresh();

        var volumeRow = new DockPanel { Margin = new Thickness(0, 2, 0, 4) };
        DockPanel.SetDock(_mute, Dock.Left);
        DockPanel.SetDock(_volumeValue, Dock.Right);
        _volumeValue.Width = 38;
        _volumeValue.TextAlignment = TextAlignment.Right;
        _volumeValue.VerticalAlignment = VerticalAlignment.Center;
        _volume.VerticalAlignment = VerticalAlignment.Center;
        _volume.Margin = new Thickness(4, 0, 4, 0);
        volumeRow.Children.Add(_mute);
        volumeRow.Children.Add(_volumeValue);
        volumeRow.Children.Add(_volume);

        // nom de la sortie : un clic ouvre la liste des sorties de Windows (basculer directement demande une API non officielle)
        var deviceRow = new DockPanel { Background = Brushes.Transparent, Cursor = System.Windows.Input.Cursors.Hand, ToolTip = "Changer de sortie audio", Margin = new Thickness(0, 0, 0, 8) };
        deviceRow.MouseLeftButtonDown += (_, e) => e.Handled = true;
        deviceRow.MouseLeftButtonUp += (_, e) => { e.Handled = true; Run("ms-settings:sound", closeHub: true); };
        var chevron = Icons.Shape("chevronRight", 12, Brushes.Gray);
        DockPanel.SetDock(chevron, Dock.Right);
        deviceRow.Children.Add(chevron);
        deviceRow.Children.Add(_device);

        var net = new Grid { Margin = new Thickness(0, 0, 0, 8) };
        net.ColumnDefinitions.Add(new ColumnDefinition());
        net.ColumnDefinitions.Add(new ColumnDefinition());
        net.Children.Add(Stat("↓", _down, 0));
        net.Children.Add(Stat("↑", _up, 1));

        var buttons = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center };
        buttons.Children.Add(WidgetUi.IconButton("lock", "Verrouiller", () => { CloseHub(); LockWorkStation(); }));
        buttons.Children.Add(WidgetUi.IconButton("moon", "Mettre en veille", () => { CloseHub(); SetSuspendState(false, false, false); }));
        buttons.Children.Add(WidgetUi.IconButton("camera", "Capture d'écran", () => Run("ms-screenclip:", closeHub: true)));

        var root = new StackPanel();
        root.Children.Add(title);
        root.Children.Add(volumeRow);
        root.Children.Add(deviceRow);
        root.Children.Add(net);
        root.Children.Add(buttons);
        View = root;
        Refresh();
    }

    public FrameworkElement View { get; }
    public TextParts Parts { get; }
    public FrameworkElement? CreateSettingsView() => null;
    public void ApplyOptions() { }

    public void Resume()
    {
        // la sortie par defaut a pu changer (casque branche) : on la relit a chaque ouverture
        _audio.Dispose();
        _audio = new AudioEndpoint();
        _lastNet = SystemMath.NetworkTotals();
        _lastNetAt = DateTime.Now;
        Refresh();
        _tick.Start();
    }

    public void Pause() => _tick.Stop();

    public void Dispose()
    {
        _tick.Stop();
        _audio.Dispose();
    }

    private UIElement Stat(string arrow, TextBlock value, int column)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal };
        row.Children.Add(Parts.Create("labels", arrow + " "));
        row.Children.Add(value);
        Grid.SetColumn(row, column);
        return row;
    }

    private void Refresh()
    {
        _updating = true; // le curseur suit le volume sans le renvoyer a Windows
        var v = _audio.Volume;
        _volume.IsEnabled = _mute.IsEnabled = v != null;
        _volume.Value = (v ?? 0) * 100;
        TextParts.SetText(_volumeValue, v == null ? "—" : $"{v * 100:0} %");
        WidgetUi.SetIcon(_mute, _audio.Muted ? "mute" : "volume");
        TextParts.SetText(_device, _audio.DeviceName.Length > 0 ? _audio.DeviceName : "Aucune sortie audio");
        _updating = false;

        var now = SystemMath.NetworkTotals();
        var elapsed = DateTime.Now - _lastNetAt;
        if (_lastNetAt != default)
        {
            TextParts.SetText(_down, SystemMath.Rate(SystemMath.PerSecond(_lastNet.r, now.received, elapsed)));
            TextParts.SetText(_up, SystemMath.Rate(SystemMath.PerSecond(_lastNet.s, now.sent, elapsed)));
        }
        _lastNet = now;
        _lastNetAt = DateTime.Now;
    }

    private void CloseHub() => (Window.GetWindow(View) as Hub.Windows.HubWindow)?.CloseHub();

    private void Run(string target, bool closeHub)
    {
        if (closeHub) CloseHub(); // sinon la capture d'ecran montrerait le hub
        try { Process.Start(new ProcessStartInfo(target) { UseShellExecute = true })?.Dispose(); } catch (Exception) { }
    }

    [DllImport("user32.dll")] private static extern bool LockWorkStation();
    [DllImport("powrprof.dll")] private static extern bool SetSuspendState(bool hibernate, bool forceCritical, bool disableWakeEvent);
}
