using System.Xml.Linq;
using Hub.Interop;

namespace Hub.Tests;

public class ToastTests
{
    [Fact]
    public void Xml_EchappeLesCaracteres()
    {
        var xml = Toasts.Xml("A & <B>", "corps \"x\"");
        Assert.Contains("A &amp; &lt;B&gt;", xml);
        XDocument.Parse(xml);
    }

    [Fact]
    public void Xml_DeuxTextes()
    {
        var texts = XDocument.Parse(Toasts.Xml("Titre", "Corps")).Descendants("text").Select(t => t.Value).ToList();
        Assert.Equal(new[] { "Titre", "Corps" }, texts);
    }
}

public class TimerAlertTests
{
    // QUNS : 5 = accepte les notifications ; 2 = occupé (plein écran) ; 3 = jeu D3D plein écran ; 4 = présentation ; 6 = ne pas déranger (heures calmes)
    [Fact] public void ToastOk_NotifsAcceptees_HubFerme_ToastSeul() =>
        Assert.Equal((false, false), Hub.Widgets.TimerAlert.Extra(toastShown: true, notificationState: 5, hubOpen: false));

    [Theory]
    [InlineData(2)]
    [InlineData(3)]
    [InlineData(6)]
    public void NePasDeranger_SonEtFenetre(int state) =>
        Assert.Equal((true, true), Hub.Widgets.TimerAlert.Extra(true, state, false));

    [Fact] public void HubOuvert_SonEtFenetre() =>
        Assert.Equal((true, true), Hub.Widgets.TimerAlert.Extra(true, 5, true));

    [Fact] public void ToastImpossible_SonEtFenetre() =>
        Assert.Equal((true, true), Hub.Widgets.TimerAlert.Extra(false, 5, false));
}
