using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows;

namespace Hub.Interop;

public enum HookButton { Right, Middle }

/// <summary>
/// Hook souris global bas niveau. Seuls l'appui et le relachement du bouton du geste sont examines ;
/// tout le reste passe directement a Windows.
/// </summary>
public sealed class MouseHook : IDisposable
{
    private readonly LowLevelMouseProc _proc; // garde en champ : sinon le GC le libere et Windows plante l'app
    private readonly Thread _thread;
    private IntPtr _hook;
    private uint _threadId;
    private volatile int _button = (int)HookButton.Right;
    private HookButton? _heldButton;

    /// <summary>
    /// Le hook vit sur son propre fil avec sa boucle de messages : Windows fait attendre chaque evenement souris
    /// du systeme sur ce fil, il ne doit donc jamais etre bloque par l'interface (capture, flou, GC).
    /// Pressed/Released sont appeles sur ce fil.
    /// </summary>
    public MouseHook()
    {
        _proc = HookProc;
        using var started = new ManualResetEventSlim();
        _thread = new Thread(() =>
        {
            _threadId = GetCurrentThreadId();
            using (var module = Process.GetCurrentProcess().MainModule!)
                _hook = SetWindowsHookEx(WH_MOUSE_LL, _proc, GetModuleHandle(module.ModuleName), 0);
            started.Set();
            while (GetMessage(out var msg, IntPtr.Zero, 0, 0) > 0) { TranslateMessage(ref msg); DispatchMessage(ref msg); }
            if (_hook != IntPtr.Zero) UnhookWindowsHookEx(_hook);
        }) { IsBackground = true, Name = "Hub mouse hook", Priority = ThreadPriority.AboveNormal };
        _thread.Start();
        started.Wait();
    }

    public bool Installed => _hook != IntPtr.Zero;

    public HookButton Button { get => (HookButton)_button; set => _button = (int)value; }

    /// <summary>Renvoie true pour RETENIR l'evenement (il n'atteint pas Windows). Point en pixels physiques.</summary>
    public Func<HookButton, Point, bool>? Pressed;
    public Func<HookButton, Point, bool>? Released;

    private IntPtr HookProc(int code, IntPtr wParam, IntPtr lParam)
    {
        // une exception ne peut pas remonter a travers Windows : elle tuerait l'app. On laisse passer le clic.
        if (code >= 0) try
        {
            int msg = wParam.ToInt32();
            var button = _heldButton ?? Button;
            var (down, up) = button == HookButton.Right ? (WM_RBUTTONDOWN, WM_RBUTTONUP) : (WM_MBUTTONDOWN, WM_MBUTTONUP);
            // les mouvements (l'immense majorite) repartent tout de suite, sans rien decoder
            if (msg == down || msg == up)
            {
                var info = Marshal.PtrToStructure<MSLLHOOKSTRUCT>(lParam);
                // nos propres clics rejoues sont marques « injectes » : on les laisse passer, sinon boucle infinie
                if ((info.flags & LLMHF_INJECTED) == 0)
                {
                    var p = new Point(info.pt.X, info.pt.Y);
                    if (msg == down && Pressed?.Invoke(button, p) == true)
                    {
                        _heldButton = button;
                        return (IntPtr)1;
                    }
                    if (msg == up && _heldButton != null)
                    {
                        _heldButton = null;
                        if (Released?.Invoke(button, p) == true) return (IntPtr)1;
                    }
                }
            }
        }
        catch (Exception) { }
        return CallNextHookEx(_hook, code, wParam, lParam);
    }

    /// <summary>Rejoue un clic : appui a downAt, relachement a upAt (pixels physiques). A appeler hors du hook.</summary>
    public static void Replay(HookButton button, Point downAt, Point upAt)
    {
        var (down, up) = button == HookButton.Right ? (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP) : (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP);
        var inputs = new[]
        {
            Mouse(downAt, MOUSEEVENTF_MOVE), Mouse(downAt, down),
            Mouse(upAt, MOUSEEVENTF_MOVE), Mouse(upAt, up),
        };
        SendInput((uint)inputs.Length, inputs, Marshal.SizeOf<INPUT>());
    }

    /// <summary>Classe de la fenetre racine sous le point (pixels physiques).</summary>
    public static string RootClassAt(Point p)
    {
        var hwnd = WindowFromPoint(new POINT { X = (int)p.X, Y = (int)p.Y });
        if (hwnd == IntPtr.Zero) return "";
        var root = GetAncestor(hwnd, GA_ROOT);
        var sb = new StringBuilder(256);
        GetClassName(root == IntPtr.Zero ? hwnd : root, sb, sb.Capacity);
        return sb.ToString();
    }

    public void Dispose()
    {
        if (_threadId == 0) return;
        PostThreadMessage(_threadId, WM_QUIT, IntPtr.Zero, IntPtr.Zero); // le fil retire le hook et se termine
        _thread.Join(1000);
        _threadId = 0;
    }

    private static INPUT Mouse(Point p, uint flags)
    {
        // coordonnees absolues normalisees 0-65535 sur l'ecran virtuel (tous les ecrans)
        int vx = GetSystemMetrics(SM_XVIRTUALSCREEN), vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        int vw = Math.Max(1, GetSystemMetrics(SM_CXVIRTUALSCREEN) - 1), vh = Math.Max(1, GetSystemMetrics(SM_CYVIRTUALSCREEN) - 1);
        return new INPUT
        {
            type = INPUT_MOUSE,
            mi = new MOUSEINPUT
            {
                dx = (int)Math.Round((p.X - vx) * 65535.0 / vw),
                dy = (int)Math.Round((p.Y - vy) * 65535.0 / vh),
                dwFlags = flags | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
            },
        };
    }

    private const int WH_MOUSE_LL = 14, GA_ROOT = 2, INPUT_MOUSE = 0;
    private const int WM_RBUTTONDOWN = 0x0204, WM_RBUTTONUP = 0x0205, WM_MBUTTONDOWN = 0x0207, WM_MBUTTONUP = 0x0208;
    private const uint LLMHF_INJECTED = 0x1;
    private const uint MOUSEEVENTF_MOVE = 0x1, MOUSEEVENTF_RIGHTDOWN = 0x8, MOUSEEVENTF_RIGHTUP = 0x10,
                       MOUSEEVENTF_MIDDLEDOWN = 0x20, MOUSEEVENTF_MIDDLEUP = 0x40, MOUSEEVENTF_VIRTUALDESK = 0x4000, MOUSEEVENTF_ABSOLUTE = 0x8000;
    private const int SM_XVIRTUALSCREEN = 76, SM_YVIRTUALSCREEN = 77, SM_CXVIRTUALSCREEN = 78, SM_CYVIRTUALSCREEN = 79;

    private const uint WM_QUIT = 0x0012;
    [StructLayout(LayoutKind.Sequential)] private struct MSG { public IntPtr hwnd; public uint message; public IntPtr wParam, lParam; public uint time; public POINT pt; }
    [DllImport("user32.dll")] private static extern int GetMessage(out MSG msg, IntPtr hwnd, uint min, uint max);
    [DllImport("user32.dll")] private static extern bool TranslateMessage(ref MSG msg);
    [DllImport("user32.dll")] private static extern IntPtr DispatchMessage(ref MSG msg);
    [DllImport("user32.dll")] private static extern bool PostThreadMessage(uint thread, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("kernel32.dll")] private static extern uint GetCurrentThreadId();

    private delegate IntPtr LowLevelMouseProc(int code, IntPtr wParam, IntPtr lParam);
    [StructLayout(LayoutKind.Sequential)] private struct POINT { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] private struct MSLLHOOKSTRUCT { public POINT pt; public uint mouseData, flags, time; public IntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Sequential)] private struct MOUSEINPUT { public int dx, dy; public uint mouseData, dwFlags, time; public IntPtr dwExtraInfo; }
    // INPUT contient une union (souris/clavier/materiel) : la souris est la plus grande, on s'en contente
    [StructLayout(LayoutKind.Sequential)] private struct INPUT { public int type; public MOUSEINPUT mi; }

    [DllImport("user32.dll", SetLastError = true)] private static extern IntPtr SetWindowsHookEx(int id, LowLevelMouseProc proc, IntPtr module, uint thread);
    [DllImport("user32.dll")] private static extern bool UnhookWindowsHookEx(IntPtr hook);
    [DllImport("user32.dll")] private static extern IntPtr CallNextHookEx(IntPtr hook, int code, IntPtr wParam, IntPtr lParam);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] private static extern IntPtr GetModuleHandle(string name);
    [DllImport("user32.dll")] private static extern uint SendInput(uint count, INPUT[] inputs, int size);
    [DllImport("user32.dll")] private static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32.dll")] private static extern IntPtr GetAncestor(IntPtr hwnd, int flags);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetClassName(IntPtr hwnd, StringBuilder name, int max);
    [DllImport("user32.dll")] private static extern int GetSystemMetrics(int index);
}
