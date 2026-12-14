namespace Hub.Core;

public sealed record WidgetType(string Id, string DisplayName, double DefaultW, double DefaultH,
                                Func<WidgetInstance, IWidget> Factory, string Icon = "");

public sealed class WidgetRegistry
{
    private readonly List<WidgetType> _types = new();

    public IReadOnlyList<WidgetType> All => _types;

    public void Register(WidgetType type) => _types.Add(type);

    // la fabrique n'est appelee qu'ici : un type jamais pose sur le hub n'est jamais charge
    public IWidget? Create(WidgetInstance instance) =>
        _types.FirstOrDefault(t => t.Id == instance.Type)?.Factory(instance);
}
