//! Vraies notifications Windows pour une app non empaquetée (`Toasts.cs`) : un identifiant d'application
//! déclaré dans le registre utilisateur suffit. En cas d'échec, l'appelant garde son repli (petite fenêtre).

use crate::reg;
use windows::core::HSTRING;
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

pub const APP_ID: &str = "Hub.Desktop";

pub fn register() {
    reg::set_string(&format!(r"Software\Classes\AppUserModelId\{APP_ID}"), "DisplayName", "Hub");
}

/// Comme `SecurityElement.Escape` : & < > " '
fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

pub fn xml(title: &str, body: &str) -> String {
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual>\
         <audio src=\"ms-winsoundevent:Notification.Looping.Alarm\" loop=\"false\"/></toast>",
        escape(title),
        escape(body)
    )
}

/// Vérifie que le XML est accepté par Windows (sans rien afficher).
pub fn parse(xml: &str) -> windows::core::Result<XmlDocument> {
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(xml))?;
    Ok(doc)
}

pub fn show(title: &str, body: &str) -> bool {
    let run = || -> windows::core::Result<()> {
        let toast = ToastNotification::CreateToastNotification(&parse(&xml(title, body))?)?;
        // pas de lecture de notifier.Setting : Windows lève « élément introuvable » pour une app non empaquetée
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?.Show(&toast)
    };
    run().is_ok()
}
