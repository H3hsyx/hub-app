//! Applications installées et leurs icônes (`ShellApps` du C#), par le dossier virtuel « shell:AppsFolder ».

use windows::core::{Interface, Result, HSTRING};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{DeleteObject, GetObjectW, BITMAP};
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, IEnumShellItems, IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SIGDN, SIGDN_NORMALDISPLAY,
    SIGDN_PARENTRELATIVEPARSING, SIIGBF_BIGGERSIZEOK,
};

/// Pixels BGRA prémultipliés, de haut en bas.
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

pub struct App {
    pub name: String,
    pub id: String,
}

/// COM en appartement simple le temps d'un appel au shell (à utiliser sur un fil de travail).
struct Apartment(bool);
impl Apartment {
    fn new() -> Self {
        // SAFETY: initialisation COM du fil, équilibrée par Drop si elle a réussi.
        Apartment(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: équilibre l'initialisation ci-dessus ; tous les objets COM du fil sont déjà libérés.
            unsafe { CoUninitialize() };
        }
    }
}

/// Toutes les applis installées, triées par nom.
pub fn installed() -> Vec<App> {
    let _com = Apartment::new();
    list().unwrap_or_default()
}

fn list() -> Result<Vec<App>> {
    let mut apps = Vec::new();
    // SAFETY: énumération COM ; chaque élément est possédé et libéré.
    unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(&HSTRING::from("shell:AppsFolder"), None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut one = [None];
            let mut n = 0;
            if items.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            let Some(item) = one[0].take() else { break };
            if let (Some(name), Some(id)) = (display_name(&item, SIGDN_NORMALDISPLAY), display_name(&item, SIGDN_PARENTRELATIVEPARSING)) {
                if !name.trim().is_empty() && !id.trim().is_empty() {
                    apps.push(App { name, id });
                }
            }
        }
    }
    apps.sort_by_key(|a| a.name.to_lowercase());
    Ok(apps)
}

/// # Safety
/// `item` doit être un élément valide du shell.
unsafe fn display_name(item: &IShellItem, kind: SIGDN) -> Option<String> {
    let p = item.GetDisplayName(kind).ok()?;
    let s = p.to_string().ok();
    CoTaskMemFree(Some(p.0.cast()));
    s
}

/// Icône d'une appli par son identifiant exact.
pub fn icon(id: &str, size: i32) -> Option<Pixels> {
    let _com = Apartment::new();
    image(id, size)
}

fn image(id: &str, size: i32) -> Option<Pixels> {
    // SAFETY: le bitmap renvoyé est lu puis détruit ; bmBits est vérifié avant lecture.
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(format!("shell:AppsFolder\\{id}")), None).ok()?;
        let bmp = item.cast::<IShellItemImageFactory>().ok()?.GetImage(SIZE { cx: size, cy: size }, SIIGBF_BIGGERSIZEOK).ok()?;
        let mut b = BITMAP::default();
        let read = GetObjectW(bmp.into(), std::mem::size_of::<BITMAP>() as i32, Some((&mut b as *mut BITMAP).cast()));
        let pixels = (read != 0 && b.bmBitsPixel == 32 && !b.bmBits.is_null()).then(|| {
            let (h, stride) = (b.bmHeight.unsigned_abs() as usize, b.bmWidthBytes as usize);
            let raw = std::slice::from_raw_parts(b.bmBits.cast::<u8>(), stride * h);
            // image enregistrée de bas en haut : on la remet à l'endroit
            let data = (0..h).rev().flat_map(|y| &raw[y * stride..y * stride + b.bmWidth as usize * 4]).copied().collect();
            Pixels { width: b.bmWidth as u32, height: h as u32, data }
        });
        let _ = DeleteObject(bmp.into());
        pixels
    }
}

/// Logo de l'appli qui joue (« Spotify.exe », « SpotifyAB…!Spotify ») : identifiant direct, sinon par le nom.
pub fn logo_for(app_id: &str, size: i32) -> Option<Pixels> {
    if app_id.trim().is_empty() {
        return None;
    }
    let _com = Apartment::new();
    image(app_id, size).or_else(|| {
        let apps = list().ok()?;
        let id = app_id.to_lowercase();
        let base = id.split('!').next().unwrap_or("");
        let base = base.rsplit(['\\', '/']).next().unwrap_or("");
        let name = base.rsplit_once('.').map_or(base, |(stem, _)| stem);
        let found = apps
            .iter()
            .find(|a| a.id.to_lowercase().ends_with(&id))
            .or_else(|| apps.iter().find(|a| a.name.to_lowercase() == name))
            .or_else(|| apps.iter().find(|a| name.chars().count() >= 3 && a.name.to_lowercase().contains(name)))?;
        image(&found.id, size)
    })
}

/// Lance une appli de shell:AppsFolder ; faux si elle n'existe pas (explorer.exe n'échouerait jamais sur un id inconnu).
pub fn launch(id: &str) -> bool {
    {
        let _com = Apartment::new();
        // SAFETY: simple vérification que l'élément existe.
        let found: Result<IShellItem> = unsafe { SHCreateItemFromParsingName(&HSTRING::from(format!("shell:AppsFolder\\{id}")), None) };
        if found.is_err() {
            return false;
        }
    }
    std::process::Command::new("explorer.exe").arg(format!("shell:AppsFolder\\{id}")).spawn().is_ok()
}

/// Square44x44Logo du manifeste, variante « targetsize-N_altform-unplated » la plus proche (≥ size, sinon la plus grande).
pub fn unplated_logo(install_dir: &std::path::Path, app_id: &str, size: u32) -> Option<std::path::PathBuf> {
    let manifest = std::fs::read_to_string(install_dir.join("AppxManifest.xml")).ok()?;
    let rel = manifest_logo(&manifest, app_id)?;
    let logo = install_dir.join(rel.replace('\\', "/"));
    let folder = logo.parent()?;
    let stem = logo.file_stem()?.to_string_lossy().to_lowercase();
    let mut found: Vec<(std::path::PathBuf, u32)> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            if !name.starts_with(&format!("{stem}.")) || name.contains("contrast-") {
                return None;
            }
            let n = name.split("targetsize-").nth(1)?.strip_suffix("_altform-unplated.png")?.parse::<u32>().ok()?;
            Some((e.path(), n))
        })
        .collect();
    // la plus petite assez grande, sinon la plus grande
    found.sort_by_key(|(_, n)| (u32::from(*n < size), if *n < size { u32::MAX - n } else { *n }));
    found.into_iter().next().map(|(p, _)| p)
}

/// Attribut Square44x44Logo de l'élément `<Application Id="…">` du manifeste.
pub fn manifest_logo(manifest: &str, app_id: &str) -> Option<String> {
    let mut rest = manifest;
    while let Some(i) = rest.find("<Application") {
        let after = &rest[i + 12..];
        let end = after.find("</Application>").unwrap_or(after.len());
        let element = &after[..end];
        let head = &element[..element.find('>').unwrap_or(element.len())];
        if head.contains(&format!("Id=\"{app_id}\"")) {
            let key = "Square44x44Logo=\"";
            let v = &element[element.find(key)? + key.len()..];
            return Some(v[..v.find('"')?].to_owned());
        }
        rest = &after[end..];
    }
    None
}

/// Logo haute définition d'une appli du Store (id « famille!appli ») : octets du PNG ; `None` si introuvable.
pub fn packaged_logo(id: &str, size: u32) -> Option<Vec<u8>> {
    let (family, app) = id.split_once('!').filter(|(f, _)| !f.is_empty())?;
    let _com = Apartment::new();
    let pm = windows::Management::Deployment::PackageManager::new().ok()?;
    let package = pm.FindPackagesByUserSecurityIdPackageFamilyName(&HSTRING::new(), &HSTRING::from(family)).ok()?.into_iter().next()?;
    let dir = std::path::PathBuf::from(package.InstalledPath().ok()?.to_string());
    if let Some(file) = unplated_logo(&dir, app, size) {
        return std::fs::read(file).ok();
    }
    // sinon le logo que Windows donne pour l'entrée de l'appli
    let entries = package.GetAppListEntriesAsync().ok()?.get().ok()?;
    for entry in entries {
        if !entry.AppUserModelId().ok()?.to_string().eq_ignore_ascii_case(id) {
            continue;
        }
        let stream = entry
            .DisplayInfo()
            .ok()?
            .GetLogo(windows::Foundation::Size { Width: size as f32, Height: size as f32 })
            .ok()?
            .OpenReadAsync()
            .ok()?
            .get()
            .ok()?;
        return read_stream(&stream);
    }
    None
}

/// Logo par identifiant Windows, y compris pour les notifications hors Store.
pub fn display_logo(id: &str, size: u32) -> Option<Vec<u8>> {
    let _com = Apartment::new();
    let info = windows::ApplicationModel::AppInfo::GetFromAppUserModelId(&HSTRING::from(id)).ok()?;
    display_icon(&info, size)
}
pub(crate) fn display_icon(info: &windows::ApplicationModel::AppInfo, size: u32) -> Option<Vec<u8>> {
    let stream = info
        .DisplayInfo()
        .ok()?
        .GetLogo(windows::Foundation::Size { Width: size as f32, Height: size as f32 })
        .ok()?
        .OpenReadAsync()
        .ok()?
        .get()
        .ok()?;
    read_stream(&stream)
}
fn read_stream(stream: &windows::Storage::Streams::IRandomAccessStreamWithContentType) -> Option<Vec<u8>> {
    use windows::Storage::Streams::{DataReader, IInputStream};
    let len = stream.Size().ok()? as u32;
    let reader = DataReader::CreateDataReader(&stream.cast::<IInputStream>().ok()?).ok()?;
    reader.LoadAsync(len).ok()?.get().ok()?;
    let mut data = vec![0u8; len as usize];
    reader.ReadBytes(&mut data).ok()?;
    Some(data)
}
