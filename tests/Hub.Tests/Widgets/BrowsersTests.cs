using Hub.Widgets;

namespace Hub.Tests.Widgets;

public class BrowsersTests
{
    [Theory]
    [InlineData(@"""C:\Program Files\Mozilla Firefox\firefox.exe""", @"C:\Program Files\Mozilla Firefox\firefox.exe")]
    [InlineData(@"""C:\Chrome\chrome.exe"" --single-argument %1", @"C:\Chrome\chrome.exe")]
    [InlineData(@"C:\Brave\brave.exe -- %1", @"C:\Brave\brave.exe")]
    [InlineData("", null)]
    public void ExeOf(string command, string? expected) => Assert.Equal(expected, Browsers.ExeOf(command));

    [Fact]
    public void Installed_SansInternetExplorer_EtExeExistant() =>
        Assert.All(Browsers.Installed(), b => { Assert.NotEqual("IEXPLORE.EXE", b.Key); Assert.True(System.IO.File.Exists(b.Exe)); });
}
