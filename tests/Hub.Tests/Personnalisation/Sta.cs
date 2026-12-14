namespace Hub.Tests.Personnalisation;

/// <summary>Execute du code WPF sur un fil STA (exige par les controles WPF).</summary>
internal static class Sta
{
    public static void Run(Action action)
    {
        Exception? error = null;
        var t = new Thread(() => { try { action(); } catch (Exception e) { error = e; } });
        t.SetApartmentState(ApartmentState.STA);
        t.Start();
        t.Join();
        if (error != null) throw new Exception("Erreur sur le fil STA", error);
    }
}
