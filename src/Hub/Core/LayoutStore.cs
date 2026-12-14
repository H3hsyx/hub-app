using System.IO;
using System.Text.Json;
using System.Windows.Media;

namespace Hub.Core;

public sealed class LayoutStore
{
    private static readonly JsonSerializerOptions Json = new() { WriteIndented = true, Converters = { new LenientStringConverter() } };

    /// <summary>
    /// Accepte un nombre ou un booleen la ou un texte est attendu (« "minutes": 5 » ecrit a la main) :
    /// sinon toute la disposition serait remplacee par celle par defaut.
    /// </summary>
    private sealed class LenientStringConverter : System.Text.Json.Serialization.JsonConverter<string>
    {
        public override string? Read(ref Utf8JsonReader reader, Type type, JsonSerializerOptions options) => reader.TokenType switch
        {
            JsonTokenType.String => reader.GetString(),
            JsonTokenType.Number => System.Text.Encoding.UTF8.GetString(reader.HasValueSequence ? System.Buffers.BuffersExtensions.ToArray(reader.ValueSequence) : reader.ValueSpan),
            JsonTokenType.True => "true",
            JsonTokenType.False => "false",
            JsonTokenType.Null => null,
            _ => throw new JsonException($"Texte attendu, trouvé {reader.TokenType}"),
        };

        public override void Write(Utf8JsonWriter writer, string value, JsonSerializerOptions options) => writer.WriteStringValue(value);
    }
    private readonly string _path;
    // lecture ratee (fichier verrouille) : on n'ecrase pas la vraie disposition avec celle par defaut
    private bool _readOnly;

    public LayoutStore(string path) => _path = path;

    public static string DefaultPath { get; } = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "Hub", "layout.json");

    public HubLayout Load()
    {
        if (!File.Exists(_path)) return HubLayout.Default();
        string text;
        try { text = ReadWithRetry(); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            _readOnly = true;
            return HubLayout.Default();
        }

        try
        {
            return Normalize(JsonSerializer.Deserialize<HubLayout>(text, Json));
        }
        catch (JsonException)
        {
            // fichier abime : on le garde de cote pour ne rien perdre, et on repart du defaut
            try { File.WriteAllText(_path + ".bak", text); } catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
            return HubLayout.Default();
        }
    }

    public void Save(HubLayout layout)
    {
        if (_readOnly) throw new IOException("La disposition n'a pas pu être lue : sauvegarde désactivée pour ne pas l'écraser.");
        Directory.CreateDirectory(Path.GetDirectoryName(_path)!);
        var tmp = _path + ".tmp";
        using (var fs = new FileStream(tmp, FileMode.Create, FileAccess.Write, FileShare.None))
        {
            JsonSerializer.Serialize(fs, layout, Json);
            fs.Flush(flushToDisk: true); // donnees sur le disque avant le renommage : survit a une coupure
        }
        File.Move(tmp, _path, overwrite: true);
    }

    /// <summary>Comme Save, mais renvoie false au lieu de lever (disque plein, fichier verrouille…).</summary>
    public bool TrySave(HubLayout layout)
    {
        try { Save(layout); return true; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return false; }
    }

    private string ReadWithRetry()
    {
        try { return File.ReadAllText(_path); }
        catch (IOException)
        {
            Thread.Sleep(200); // un antivirus ou une synchro tient souvent le fichier un court instant
            return File.ReadAllText(_path);
        }
    }

    /// <summary>Remplace les valeurs nulles ou invalides d'un fichier modifie a la main.</summary>
    private static HubLayout Normalize(HubLayout? layout)
    {
        layout ??= HubLayout.Default();
        layout.Widgets = (layout.Widgets ?? new()).Where(w => w != null).ToList();
        layout.Settings ??= new HubSettings();
        layout.Settings.OpenHotkey ??= "";
        layout.Settings.GestureButton ??= "Middle";
        foreach (var w in layout.Widgets)
        {
            w.Type ??= "";
            w.Options ??= new();
            w.Style ??= new WidgetStyle();
            if (!IsColor(w.Style.Background)) w.Style.Background = "#FFFFFF";
            w.Style.CornerRadius = Math.Max(0, w.Style.CornerRadius);
            w.Style.Opacity = Math.Clamp(w.Style.Opacity, 0, 1);
            w.TextStyles = (w.TextStyles ?? new()).Where(kv => kv.Value != null).ToDictionary(kv => kv.Key, kv => kv.Value);
        }
        return layout;
    }

    private static bool IsColor(string? s) => TextStyleResolver.ParseColor(s) != null;
}
