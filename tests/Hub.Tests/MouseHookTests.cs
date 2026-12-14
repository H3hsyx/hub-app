using Hub.Interop;

namespace Hub.Tests;

public class MouseHookTests
{
    [Fact]
    public void Hook_InstalleSurSonFilEtSArretePropement()
    {
        var hook = new MouseHook(); // aucun Pressed/Released : ne retient rien, laisse tout passer
        Assert.True(hook.Installed);
        var t = Task.Run(hook.Dispose);
        Assert.True(t.Wait(3000), "Dispose ne doit pas bloquer");
    }
}
