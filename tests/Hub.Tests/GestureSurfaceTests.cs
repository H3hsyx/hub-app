using Hub.Core;

namespace Hub.Tests;

public class GestureSurfaceTests
{
    [Theory]
    [InlineData("Progman")]
    [InlineData("WorkerW")]
    [InlineData("Shell_TrayWnd")]
    [InlineData("Shell_SecondaryTrayWnd")]
    public void BureauEtBarre_Surface(string cls) => Assert.True(GestureSurface.IsSurface(cls));

    [Theory]
    [InlineData("Chrome_WidgetWin_1")]
    [InlineData("UnityWndClass")]
    [InlineData("CabinetWClass")]
    [InlineData("")]
    public void AutresFenetres_PasSurface(string cls) => Assert.False(GestureSurface.IsSurface(cls));
}
