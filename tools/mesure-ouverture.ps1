param([string]$Key = "H", [string]$Process = "Hub", [int]$Runs = 3)

Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class M {
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern IntPtr GetDC(IntPtr h);
    [DllImport("user32.dll")] public static extern int ReleaseDC(IntPtr h, IntPtr dc);
    [DllImport("gdi32.dll")] public static extern uint GetPixel(IntPtr dc, int x, int y);
    [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
    [DllImport("user32.dll")] public static extern IntPtr MonitorFromPoint(POINT p, uint f);
    [DllImport("user32.dll")] public static extern bool GetMonitorInfo(IntPtr m, ref MONITORINFO i);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    public struct POINT { public int X, Y; }
    public struct RECT { public int L, T, R, B; }
    public struct MONITORINFO { public int cb; public RECT mon, work; public uint flags; }
    public static void Hotkey(byte key) {
        keybd_event(0x5B, 0, 0, UIntPtr.Zero); keybd_event(0x12, 0, 0, UIntPtr.Zero);
        keybd_event(key, 0, 0, UIntPtr.Zero); keybd_event(key, 0, 2, UIntPtr.Zero);
        keybd_event(0x12, 0, 2, UIntPtr.Zero); keybd_event(0x5B, 0, 2, UIntPtr.Zero);
    }
    public static void Esc() { keybd_event(0x1B, 0, 0, UIntPtr.Zero); keybd_event(0x1B, 0, 2, UIntPtr.Zero); }
    // temps (ms) jusqu'a ce qu'au moins 2 des points changent nettement ; -1 si rien en 3 s
    public static double WaitChange(int[] xs, int[] ys) {
        var dc = GetDC(IntPtr.Zero);
        var before = new uint[xs.Length];
        for (int i = 0; i < xs.Length; i++) before[i] = GetPixel(dc, xs[i], ys[i]);
        var sw = System.Diagnostics.Stopwatch.StartNew();
        Hotkey(KeyCode);
        while (sw.ElapsedMilliseconds < 3000) {
            int changed = 0;
            for (int i = 0; i < xs.Length; i++) {
                uint a = before[i], b = GetPixel(dc, xs[i], ys[i]);
                int d = Math.Abs((int)(a & 255) - (int)(b & 255)) + Math.Abs((int)((a >> 8) & 255) - (int)((b >> 8) & 255)) + Math.Abs((int)((a >> 16) & 255) - (int)((b >> 16) & 255));
                if (d > 24) changed++;
            }
            if (changed >= 2) { ReleaseDC(IntPtr.Zero, dc); return sw.Elapsed.TotalMilliseconds; }
        }
        ReleaseDC(IntPtr.Zero, dc);
        return -1;
    }
    public static byte KeyCode;
}
"@

[M]::SetProcessDPIAware() | Out-Null
[M]::KeyCode = [byte][char]$Key
$p = New-Object M+POINT
[M]::GetCursorPos([ref]$p) | Out-Null
$info = New-Object M+MONITORINFO
$info.cb = [Runtime.InteropServices.Marshal]::SizeOf($info)
[M]::GetMonitorInfo([M]::MonitorFromPoint($p, 1), [ref]$info) | Out-Null
$m = $info.mon
$w = $m.R - $m.L; $h = $m.B - $m.T
# points du fond, loin des cartes : bords et coins interieurs
[int[]]$xs = @(($m.L + 8), ($m.L + [int]($w / 2)), ($m.R - 8), ($m.L + 8), ($m.R - 8))
[int[]]$ys = @(($m.T + [int]($h / 2)), ($m.T + 8), ($m.T + [int]($h / 2)), ($m.B - 60), ($m.B - 60))

function Mem { $x = Get-Process -Name $Process -ErrorAction SilentlyContinue | Select-Object -First 1; if ($x) { "{0,6:N1} Mo de travail, {1,6:N1} Mo prives" -f ($x.WorkingSet64 / 1MB), ($x.PrivateMemorySize64 / 1MB) } else { "processus introuvable" } }

"ecran {0}x{1} ; avant : {2}" -f $w, $h, (Mem)
for ($i = 1; $i -le $Runs; $i++) {
    $ms = [M]::WaitChange($xs, $ys)
    Start-Sleep -Milliseconds 1200
    "ouverture {0} : premier changement visible a l'ecran en {1:N0} ms ; ouvert : {2}" -f $i, $ms, (Mem)
    [M]::Esc()
    Start-Sleep -Milliseconds 3000
    "            referme depuis 3 s : {0}" -f (Mem)
}
