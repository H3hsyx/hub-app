using System.Globalization;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Hub.Widgets;

public sealed record LyricLine(TimeSpan At, string Text);
public sealed record QueueItem(string Title, string Artist, string? Cover);

/// <summary>Paroles synchronisees : LRCLIB (gratuit, sans cle). Seuls le titre, l'artiste et la duree sont envoyes.</summary>
public static class Lyrics
{
    private static readonly Regex Tag = new(@"\[(\d+):(\d+(?:[.,]\d+)?)\]", RegexOptions.Compiled);

    /// <summary>Texte LRC (« [01:02.50] paroles ») -> lignes triees ; les lignes vides restent (pauses instrumentales).</summary>
    public static List<LyricLine> Parse(string? lrc)
    {
        var lines = new List<LyricLine>();
        foreach (var raw in (lrc ?? "").Split('\n'))
        {
            var tags = Tag.Matches(raw);
            if (tags.Count == 0) continue;
            var text = raw[(tags[^1].Index + tags[^1].Length)..].Trim();
            foreach (Match m in tags)
            {
                var seconds = double.Parse(m.Groups[2].Value.Replace(',', '.'), CultureInfo.InvariantCulture);
                lines.Add(new LyricLine(TimeSpan.FromMinutes(int.Parse(m.Groups[1].Value, CultureInfo.InvariantCulture)) + TimeSpan.FromSeconds(seconds), text));
            }
        }
        return lines.OrderBy(l => l.At).ToList();
    }

    /// <summary>Ligne en cours a cette position ; -1 avant la premiere.</summary>
    public static int IndexAt(IReadOnlyList<LyricLine> lines, TimeSpan position)
    {
        int lo = 0, hi = lines.Count - 1, found = -1;
        while (lo <= hi)
        {
            var mid = (lo + hi) / 2;
            if (lines[mid].At <= position) { found = mid; lo = mid + 1; } else hi = mid - 1;
        }
        return found;
    }

    /// <summary>« Hot (Remix) [feat. Gunna] » -> « Hot (Remix) » : les invites genent la recherche.</summary>
    public static string CleanTitle(string title) =>
        Regex.Replace(title, @"\s*[\(\[](feat\.?|ft\.?|with)\s[^\)\]]*[\)\]]", "", RegexOptions.IgnoreCase).Trim();

    public static async Task<List<LyricLine>> FindAsync(string title, string artist, TimeSpan duration)
    {
        var track = Uri.EscapeDataString(CleanTitle(title));
        var who = Uri.EscapeDataString(artist.Split(',')[0].Trim());
        try
        {
            var d = (int)Math.Round(duration.TotalSeconds);
            using var exact = await WidgetHttp.Client.GetAsync($"https://lrclib.net/api/get?track_name={track}&artist_name={who}" + (d > 0 ? $"&duration={d}" : ""));
            if (exact.IsSuccessStatusCode && Parse(Synced(await exact.Content.ReadAsStringAsync())) is { Count: > 0 } lines) return lines;
            var json = await WidgetHttp.Client.GetStringAsync($"https://lrclib.net/api/search?track_name={track}&artist_name={who}");
            using var doc = JsonDocument.Parse(json);
            if (doc.RootElement.ValueKind != JsonValueKind.Array) return new();
            var best = doc.RootElement.EnumerateArray()
                .Where(e => e.TryGetProperty("syncedLyrics", out var s) && s.ValueKind == JsonValueKind.String)
                .OrderBy(e => e.TryGetProperty("duration", out var du) && du.ValueKind == JsonValueKind.Number ? Math.Abs(du.GetDouble() - duration.TotalSeconds) : 999)
                .Select(e => e.GetProperty("syncedLyrics").GetString()).FirstOrDefault();
            return Parse(best);
        }
        catch (Exception) { return new(); } // pas de reseau, service en panne : simplement pas de paroles
    }

    private static string? Synced(string json)
    {
        try
        {
            using var doc = JsonDocument.Parse(json);
            return doc.RootElement.TryGetProperty("syncedLyrics", out var s) && s.ValueKind == JsonValueKind.String ? s.GetString() : null;
        }
        catch (JsonException) { return null; }
    }
}

/// <summary>
/// Connexion facultative au compte Spotify (OAuth PKCE, sans secret) pour la file d'attente.
/// Le jeton de rafraichissement est chiffre (DPAPI) dans les options du widget.
/// </summary>
public static class SpotifyApi
{
    public const int Port = 43821;
    public const string RedirectUri = "http://127.0.0.1:43821/callback";
    private const string Scopes = "user-read-playback-state user-read-currently-playing";

    public sealed record Tokens(string Access, string? Refresh, DateTime ExpiresAt);

    public static string Base64Url(byte[] data) => Convert.ToBase64String(data).TrimEnd('=').Replace('+', '-').Replace('/', '_');

    public static string Challenge(string verifier) => Base64Url(SHA256.HashData(Encoding.ASCII.GetBytes(verifier)));

    /// <summary>« GET /callback?code=abc&amp;state=xyz HTTP/1.1 » -> parametres ; null si ce n'est pas le retour de Spotify.</summary>
    public static Dictionary<string, string>? ParseCallback(string requestLine)
    {
        var parts = requestLine.Split(' ');
        if (parts.Length < 2 || !parts[1].StartsWith("/callback", StringComparison.Ordinal)) return null;
        var q = parts[1].IndexOf('?');
        var result = new Dictionary<string, string>();
        if (q < 0) return result;
        foreach (var pair in parts[1][(q + 1)..].Split('&', StringSplitOptions.RemoveEmptyEntries))
        {
            var eq = pair.IndexOf('=');
            if (eq > 0) result[Uri.UnescapeDataString(pair[..eq])] = Uri.UnescapeDataString(pair[(eq + 1)..].Replace('+', ' '));
        }
        return result;
    }

    /// <summary>Ouvre la page Spotify, attend le retour sur 127.0.0.1 et renvoie les jetons ; null si refuse ou delai depasse.</summary>
    public static async Task<Tokens?> LoginAsync(string clientId, string? browser)
    {
        var verifier = Base64Url(RandomNumberGenerator.GetBytes(48));
        var state = Base64Url(RandomNumberGenerator.GetBytes(16));
        var url = "https://accounts.spotify.com/authorize?response_type=code" +
                  $"&client_id={Uri.EscapeDataString(clientId)}&redirect_uri={Uri.EscapeDataString(RedirectUri)}" +
                  $"&scope={Uri.EscapeDataString(Scopes)}&code_challenge_method=S256&code_challenge={Challenge(verifier)}&state={state}";
        using var timeout = new CancellationTokenSource(TimeSpan.FromMinutes(3));
        var listener = new TcpListener(IPAddress.Loopback, Port); // seulement cette machine
        listener.Start();
        try
        {
            Browsers.Open(url, browser);
            while (true)
            {
                using var client = await listener.AcceptTcpClientAsync(timeout.Token);
                await using var stream = client.GetStream();
                var buffer = new byte[4096];
                var read = await stream.ReadAsync(buffer, timeout.Token);
                var line = Encoding.ASCII.GetString(buffer, 0, read).Split("\r\n")[0];
                var query = ParseCallback(line);
                var ok = query != null && query.GetValueOrDefault("state") == state && query.ContainsKey("code");
                var page = ok ? "C'est bon, tu peux fermer cet onglet et revenir au hub." : "Connexion refusée ou expirée. Réessaie depuis les réglages du widget.";
                var body = Encoding.UTF8.GetBytes($"<!doctype html><meta charset=utf-8><body style=\"font-family:Segoe UI;background:#18171d;color:#eee;display:grid;place-items:center;height:90vh\"><h2>{page}</h2>");
                var head = Encoding.ASCII.GetBytes($"HTTP/1.1 {(query == null ? "404 Not Found" : "200 OK")}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {body.Length}\r\nConnection: close\r\n\r\n");
                await stream.WriteAsync(head, timeout.Token);
                await stream.WriteAsync(body, timeout.Token);
                if (query == null) continue; // favicon ou autre requete du navigateur
                if (!ok) return null;
                return await TokenAsync(new Dictionary<string, string>
                {
                    ["grant_type"] = "authorization_code", ["code"] = query["code"], ["redirect_uri"] = RedirectUri,
                    ["client_id"] = clientId, ["code_verifier"] = verifier,
                });
            }
        }
        catch (Exception e) when (e is OperationCanceledException or SocketException or IOException or HttpRequestException) { return null; }
        finally { listener.Stop(); }
    }

    public static Task<Tokens?> RefreshAsync(string clientId, string refresh) => TokenAsync(new Dictionary<string, string>
    {
        ["grant_type"] = "refresh_token", ["refresh_token"] = refresh, ["client_id"] = clientId,
    });

    private static async Task<Tokens?> TokenAsync(Dictionary<string, string> form)
    {
        using var response = await WidgetHttp.Client.PostAsync("https://accounts.spotify.com/api/token", new FormUrlEncodedContent(form));
        if (!response.IsSuccessStatusCode) return null;
        try
        {
            using var doc = JsonDocument.Parse(await response.Content.ReadAsStringAsync());
            var r = doc.RootElement;
            return new Tokens(r.GetProperty("access_token").GetString()!,
                r.TryGetProperty("refresh_token", out var rt) ? rt.GetString() : null,
                DateTime.UtcNow.AddSeconds(r.TryGetProperty("expires_in", out var e) ? e.GetInt32() - 60 : 3000));
        }
        catch (Exception e) when (e is JsonException or KeyNotFoundException or InvalidOperationException) { return null; }
    }

    public static async Task<List<QueueItem>?> QueueAsync(string access)
    {
        using var request = new HttpRequestMessage(HttpMethod.Get, "https://api.spotify.com/v1/me/player/queue");
        request.Headers.Authorization = new System.Net.Http.Headers.AuthenticationHeaderValue("Bearer", access);
        using var response = await WidgetHttp.Client.SendAsync(request);
        return response.IsSuccessStatusCode ? ParseQueue(await response.Content.ReadAsStringAsync()) : null;
    }

    public static List<QueueItem> ParseQueue(string json)
    {
        var items = new List<QueueItem>();
        try
        {
            using var doc = JsonDocument.Parse(json);
            if (!doc.RootElement.TryGetProperty("queue", out var queue) || queue.ValueKind != JsonValueKind.Array) return items;
            foreach (var e in queue.EnumerateArray())
            {
                var title = e.TryGetProperty("name", out var n) ? n.GetString() ?? "" : "";
                var artist = e.TryGetProperty("artists", out var a) && a.ValueKind == JsonValueKind.Array
                    ? string.Join(", ", a.EnumerateArray().Select(x => x.TryGetProperty("name", out var an) ? an.GetString() : null).Where(x => x != null))
                    : e.TryGetProperty("show", out var show) && show.TryGetProperty("name", out var sn) ? sn.GetString() ?? "" : "";
                var images = e.TryGetProperty("album", out var album) && album.TryGetProperty("images", out var ai) ? ai
                           : e.TryGetProperty("images", out var ei) ? ei : default;
                string? cover = null;
                if (images.ValueKind == JsonValueKind.Array)
                    cover = images.EnumerateArray()
                        .Select(i => (url: i.TryGetProperty("url", out var u) ? u.GetString() : null, w: i.TryGetProperty("width", out var w) && w.ValueKind == JsonValueKind.Number ? w.GetInt32() : 0))
                        .Where(i => i.url?.StartsWith("https://i.scdn.co/", StringComparison.Ordinal) == true) // seulement les images de Spotify
                        .OrderBy(i => i.w >= 64 ? i.w : int.MaxValue).Select(i => i.url).FirstOrDefault();
                if (title.Length > 0) items.Add(new QueueItem(title, artist, cover));
            }
        }
        catch (JsonException) { }
        return items;
    }
}
