//! Lecture à la demande. Aucune notification n'est persistée.
use windows::UI::Notifications::{
    KnownNotificationBindings,
    Management::{UserNotificationListener as Listener, UserNotificationListenerAccessStatus as Access},
    NotificationKinds, UserNotification,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub id: u32,
    pub app: String,
    pub app_id: String,
    pub title: String,
    pub body: String,
    pub time: i64,
}
fn line(n: UserNotification) -> windows::core::Result<Notice> {
    let binding = n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?)?;
    let mut text = binding
        .GetTextElements()?
        .into_iter()
        .filter_map(|t| t.Text().ok())
        .map(|s| s.to_string().trim().to_owned())
        .filter(|s| !s.is_empty());
    Ok(Notice {
        id: n.Id()?,
        app_id: n.AppInfo()?.AppUserModelId().map(|s| s.to_string()).unwrap_or_default(),
        app: n.AppInfo()?.DisplayInfo()?.DisplayName()?.to_string(),
        title: text.next().unwrap_or_else(|| "Notification".into()),
        body: text.collect::<Vec<_>>().join(" "),
        time: n.CreationTime()?.UniversalTime / 10_000_000 - 11644473600,
    })
}
/// Lit le logo que Windows associe à la notification, même si le shell ne reconnaît pas son identifiant.
pub fn logo(notice: &Notice) -> Option<Vec<u8>> {
    let source = Listener::Current().ok()?.GetNotification(notice.id).ok()?.AppInfo().ok()?;
    if source.AppUserModelId().ok()? != notice.app_id.as_str() {
        return None;
    }
    crate::shell_apps::display_icon(&source, 96)
}
/// Sur un fil de travail. Ne supprimer que les notifications désignées par l'utilisateur.
pub fn read(remove: &[(u32, i64)]) -> windows::core::Result<Option<Vec<Notice>>> {
    let listener = Listener::Current()?;
    if listener.GetAccessStatus()? != Access::Allowed {
        return Ok(None);
    }
    for &(id, time) in remove {
        if listener.GetNotification(id).and_then(|n| n.CreationTime()).is_ok_and(|t| t.UniversalTime / 10_000_000 - 11644473600 == time) {
            listener.RemoveNotification(id)?;
        }
    }
    let mut items: Vec<_> =
        listener.GetNotificationsAsync(NotificationKinds::Toast)?.get()?.into_iter().filter_map(|n| line(n).ok()).collect();
    items.sort_by_key(|n| std::cmp::Reverse(n.time));
    Ok(Some(items))
}
/// Appelé uniquement par le bouton d'autorisation sur le fil de l'interface.
pub fn request() -> windows::core::Result<()> {
    let _request = Listener::Current()?.RequestAccessAsync()?;
    Ok(())
}
