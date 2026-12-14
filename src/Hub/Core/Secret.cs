using System.Runtime.InteropServices;
using System.Text;

namespace Hub.Core;

/// <summary>
/// Chiffre un secret (ex. code Twitch) avec le compte Windows de l'utilisateur (DPAPI) avant de le sauvegarder :
/// le fichier de disposition ne le contient jamais en clair, et un autre compte ne peut pas le relire.
/// </summary>
public static class Secret
{
    private const string Prefix = "dpapi:";

    public static string Protect(string plain)
    {
        if (plain.Length == 0) return "";
        var data = Encoding.UTF8.GetBytes(plain);
        return Crypt(data, protect: true) is { } enc ? Prefix + Convert.ToBase64String(enc) : "";
    }

    /// <summary>Secret en clair ; « » si absent ou illisible (copie depuis un autre PC, fichier abime).</summary>
    public static string Unprotect(string? stored)
    {
        if (stored == null || !stored.StartsWith(Prefix)) return "";
        try
        {
            var dec = Crypt(Convert.FromBase64String(stored[Prefix.Length..]), protect: false);
            return dec == null ? "" : Encoding.UTF8.GetString(dec);
        }
        catch (FormatException) { return ""; }
    }

    private static byte[]? Crypt(byte[] input, bool protect)
    {
        var inBlob = new DATA_BLOB { cbData = input.Length, pbData = Marshal.AllocHGlobal(input.Length) };
        Marshal.Copy(input, 0, inBlob.pbData, input.Length);
        try
        {
            var ok = protect
                ? CryptProtectData(ref inBlob, null, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, CRYPTPROTECT_UI_FORBIDDEN, out var outBlob)
                : CryptUnprotectData(ref inBlob, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, CRYPTPROTECT_UI_FORBIDDEN, out outBlob);
            if (!ok) return null;
            try
            {
                var result = new byte[outBlob.cbData];
                Marshal.Copy(outBlob.pbData, result, 0, outBlob.cbData);
                return result;
            }
            finally { LocalFree(outBlob.pbData); }
        }
        finally { Marshal.FreeHGlobal(inBlob.pbData); }
    }

    private const int CRYPTPROTECT_UI_FORBIDDEN = 0x1;
    [StructLayout(LayoutKind.Sequential)] private struct DATA_BLOB { public int cbData; public IntPtr pbData; }
    [DllImport("crypt32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CryptProtectData(ref DATA_BLOB data, string? desc, IntPtr entropy, IntPtr reserved, IntPtr prompt, int flags, out DATA_BLOB output);
    [DllImport("crypt32.dll", SetLastError = true)]
    private static extern bool CryptUnprotectData(ref DATA_BLOB data, IntPtr desc, IntPtr entropy, IntPtr reserved, IntPtr prompt, int flags, out DATA_BLOB output);
    [DllImport("kernel32.dll")] private static extern IntPtr LocalFree(IntPtr mem);
}
