using System.Security;
using Microsoft.Win32;
using Windows.UI.Notifications;

namespace Hub.Interop;

/// <summary>
/// Vraies notifications Windows pour une app non empaquetee : un identifiant d'application declare
/// dans le registre utilisateur suffit. En cas d'echec, l'appelant garde son repli (petite fenetre).
/// </summary>
public static class Toasts
{
    public const string AppId = "Hub.Desktop";

    public static void Register()
    {
        try
        {
            using var key = Registry.CurrentUser.CreateSubKey(@"Software\Classes\AppUserModelId\" + AppId);
            key.SetValue("DisplayName", "Hub");
        }
        catch (Exception e) when (e is UnauthorizedAccessException or SecurityException or System.IO.IOException) { }
    }

    public static string Xml(string title, string body) =>
        "<toast><visual><binding template=\"ToastGeneric\">" +
        $"<text>{SecurityElement.Escape(title)}</text><text>{SecurityElement.Escape(body)}</text>" +
        "</binding></visual><audio src=\"ms-winsoundevent:Notification.Looping.Alarm\" loop=\"false\"/></toast>";

    public static bool Show(string title, string body)
    {
        try
        {
            var doc = new global::Windows.Data.Xml.Dom.XmlDocument();
            doc.LoadXml(Xml(title, body));
            // pas de lecture de notifier.Setting : Windows leve « element introuvable » pour une app non empaquetee
            // (verifie le 2026-12-01) ; la notification arrive pourtant bien dans le centre de notifications
            ToastNotificationManager.CreateToastNotifier(AppId).Show(new ToastNotification(doc));
            return true;
        }
        catch (Exception) { return false; }
    }
}
