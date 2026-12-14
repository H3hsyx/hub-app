using Hub.Interop;
using Hub.Windows;

namespace Hub.Tests;

public class HotkeyTests
{
    [Fact]
    public void Parse_WinAltH() =>
        Assert.Equal((Native.MOD_WIN | Native.MOD_ALT, 0x48u), TaskbarButton.ParseHotkey("Win+Alt+H"));

    [Fact]
    public void Parse_EspacesEtCasse() =>
        Assert.Equal((Native.MOD_CONTROL | Native.MOD_SHIFT, 0x70u), TaskbarButton.ParseHotkey(" ctrl + Maj + f1 "));

    [Theory]
    [InlineData("H")]            // sans modificateur : prendrait la touche partout
    [InlineData("Win+Alt")]      // sans touche
    [InlineData("Win+H+J")]      // deux touches
    [InlineData("Win+Truc")]     // touche inconnue
    [InlineData("")]
    public void Parse_Invalide_RetourneNull(string text) => Assert.Null(TaskbarButton.ParseHotkey(text));
}
