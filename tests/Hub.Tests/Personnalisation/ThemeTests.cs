using System.Windows;
using System.Windows.Controls.Primitives;

namespace Hub.Tests.Personnalisation;

public class ThemeTests
{
    [Fact]
    public void Theme_SeCharge_EtContientLesCles() => Sta.Run(() =>
    {
        var dict = Assert.IsType<ResourceDictionary>(Application.LoadComponent(new Uri("/Hub;component/Themes/Dark.xaml", UriKind.Relative)));
        Assert.True(dict.Contains("Hub.Bg"));
        Assert.True(dict.Contains("Hub.PrimaryButton"));
        Assert.True(dict.Contains(typeof(ScrollBar)));
    });
}
