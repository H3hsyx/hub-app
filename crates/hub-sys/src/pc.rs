//! Capteurs de Mon PC (`PcSensors`) et commandes de Volume et système : sans dépendance, indépendants de la langue de
//! Windows (noms de compteurs anglais). Tout capteur absent est ignoré (`None`), jamais d'erreur.

use std::ptr::null_mut;
use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::Performance::*;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Requête PDH : zones thermiques, moteurs 3D de la carte graphique, débits réseau.
pub struct Sensors {
    query: isize,
    thermal: isize,
    gpu: isize,
    net_in: isize,
    net_out: isize,
}

impl Sensors {
    pub fn new() -> Self {
        let mut s = Sensors { query: 0, thermal: 0, gpu: 0, net_in: 0, net_out: 0 };
        // SAFETY: requête ouverte ici, fermée dans Drop.
        unsafe {
            if PdhOpenQueryW(std::ptr::null(), 0, &mut s.query) != 0 {
                s.query = 0;
                return s;
            }
        }
        s.thermal = s.add(r"\Thermal Zone Information(*)\Temperature");
        s.gpu = s.add(r"\GPU Engine(*engtype_3D)\Utilization Percentage");
        s.net_in = s.add(r"\Network Interface(*)\Bytes Received/sec");
        s.net_out = s.add(r"\Network Interface(*)\Bytes Sent/sec");
        s.collect();
        s
    }

    fn add(&self, path: &str) -> isize {
        let mut c = 0;
        let p = wide(path);
        // SAFETY: requête valide, chemin terminé par 0.
        if unsafe { PdhAddEnglishCounterW(self.query, p.as_ptr(), 0, &mut c) } == 0 {
            c
        } else {
            0
        }
    }

    /// Un relevé de tous les compteurs ; une fois par rafraîchissement.
    pub fn collect(&self) {
        if !(self.query == 0) {
            // SAFETY: requête valide.
            unsafe { PdhCollectQueryData(self.query) };
        }
    }

    /// Valeurs valides de toutes les instances ; `None` si le compteur n'existe pas ou n'a pas encore de valeur.
    fn values(&self, counter: isize) -> Option<Vec<f64>> {
        if counter == 0 {
            return None;
        }
        let (mut size, mut count) = (0u32, 0u32);
        // SAFETY: premier appel pour la taille, puis tampon de cette taille (aligné sur 8 octets).
        unsafe {
            PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, null_mut());
            if size == 0 {
                return None;
            }
            let mut buf = vec![0u64; (size as usize).div_ceil(8)];
            let items = buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, items) != 0 {
                return None;
            }
            let v: Vec<f64> = (0..count as usize)
                .map(|i| &*items.add(i))
                .filter(|it| it.FmtValue.CStatus == 0)
                .map(|it| it.FmtValue.Anonymous.doubleValue)
                .collect();
            (!v.is_empty()).then_some(v)
        }
    }

    /// Plus chaude des zones thermiques ACPI (approximatif).
    pub fn temperature_c(&self) -> Option<f64> {
        let max = self.values(self.thermal)?.into_iter().fold(f64::MIN, f64::max);
        (max > 0.0).then(|| hub_core::pc::kelvin_to_celsius(max))
    }

    /// Utilisation 3D de la carte graphique (somme des moteurs 3D des applis).
    pub fn gpu_percent(&self) -> Option<f64> {
        Some(self.values(self.gpu)?.iter().sum::<f64>().clamp(0.0, 100.0))
    }

    /// Débits reçu et envoyé (octets/s, toutes cartes) ; `None` tant que deux relevés n'existent pas.
    pub fn network(&self) -> Option<(f64, f64)> {
        Some((self.values(self.net_in)?.iter().sum(), self.values(self.net_out)?.iter().sum()))
    }
}

impl Default for Sensors {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Sensors {
    fn drop(&mut self) {
        if !(self.query == 0) {
            // SAFETY: requête ouverte par new.
            unsafe { PdhCloseQuery(self.query) };
        }
    }
}

fn ticks(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

/// (inactif, noyau, utilisateur) depuis le démarrage.
pub fn system_times() -> (u64, u64, u64) {
    let z = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut i, mut k, mut u) = (z, z, z);
    // SAFETY: trois FILETIME valides.
    if unsafe { windows_sys::Win32::System::Threading::GetSystemTimes(&mut i, &mut k, &mut u) } != 0 {
        (ticks(i), ticks(k), ticks(u))
    } else {
        (0, 0, 0)
    }
}

/// (% utilisé, Go utilisés, Go au total).
pub fn memory() -> (f64, f64, f64) {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: structure de la bonne taille.
    unsafe {
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut m) == 0 {
            return (0.0, 0.0, 0.0);
        }
        (m.dwMemoryLoad as f64, (m.ullTotalPhys - m.ullAvailPhys) as f64 / 1e9, m.ullTotalPhys as f64 / 1e9)
    }
}

/// (% utilisé, Go libres) d'un lecteur (« C:\ ») ; (0, 0) s'il n'est pas prêt.
pub fn disk(drive: &str) -> (f64, f64) {
    let p = wide(drive);
    let (mut free, mut total, mut total_free) = (0u64, 0u64, 0u64);
    // SAFETY: chemin terminé par 0, trois compteurs valides.
    let ok = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(p.as_ptr(), &mut free, &mut total, &mut total_free) };
    if ok == 0 || total == 0 {
        return (0.0, 0.0);
    }
    (100.0 * (total - total_free) as f64 / total as f64, total_free as f64 / 1e9)
}

pub fn lock() {
    // SAFETY: appel sans paramètre.
    unsafe { windows_sys::Win32::System::Shutdown::LockWorkStation() };
}

pub fn sleep() {
    // SAFETY: mise en veille (pas d'hibernation).
    unsafe { windows_sys::Win32::System::Power::SetSuspendState(0, 0, 0) };
}

/// Volume de la sortie audio par défaut (Core Audio). Toute erreur -> valeurs nulles, jamais de panique.
pub struct Audio {
    volume: Option<windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume>,
    pub device: String,
}

/// Lit ou modifie uniquement le micro de communication Windows par défaut.
/// Une valeur explicite évite d'inverser un état modifié entre le dessin et le clic.
pub fn communications_mic(mute: Option<bool>) -> windows::core::Result<bool> {
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::*;
    // SAFETY: appels COM sur le même fil, interfaces libérées avant CoUninitialize.
    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let result = (|| {
            let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let d = e.GetDefaultAudioEndpoint(eCapture, eCommunications)?;
            let volume = d.Activate::<Endpoints::IAudioEndpointVolume>(CLSCTX_ALL, None)?;
            if let Some(value) = mute {
                volume.SetMute(value, std::ptr::null())?;
            }
            Ok(volume.GetMute()?.as_bool())
        })();
        if init.is_ok() {
            CoUninitialize();
        }
        result
    }
}

impl Audio {
    pub fn new() -> Self {
        use windows::Win32::Media::Audio::*;
        use windows::Win32::System::Com::*;
        // SAFETY: COM déjà initialisé ou initialisé ici ; objets libérés à la fin de leur portée.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let found = (|| -> windows::core::Result<(Endpoints::IAudioEndpointVolume, String)> {
                let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                let d = e.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
                let v = d.Activate::<Endpoints::IAudioEndpointVolume>(CLSCTX_ALL, None)?;
                let name = d
                    .OpenPropertyStore(STGM_READ)
                    .and_then(|s| s.GetValue(&windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName))
                    .map(|p| p.to_string())
                    .unwrap_or_default();
                Ok((v, name))
            })();
            match found {
                Ok((v, device)) => Audio { volume: Some(v), device },
                Err(_) => Audio { volume: None, device: String::new() },
            }
        }
    }

    /// 0-1 ; `None` sans sortie audio.
    pub fn volume(&self) -> Option<f64> {
        // SAFETY: interface valide.
        self.volume.as_ref().and_then(|v| unsafe { v.GetMasterVolumeLevelScalar() }.ok()).map(|x| x as f64)
    }

    pub fn set_volume(&self, x: f64) {
        if let Some(v) = &self.volume {
            // SAFETY: interface valide.
            let _ = unsafe { v.SetMasterVolumeLevelScalar(x.clamp(0.0, 1.0) as f32, std::ptr::null()) };
        }
    }

    pub fn muted(&self) -> bool {
        // SAFETY: interface valide.
        self.volume.as_ref().and_then(|v| unsafe { v.GetMute() }.ok()).is_some_and(|m| m.as_bool())
    }

    pub fn set_muted(&self, m: bool) {
        if let Some(v) = &self.volume {
            // SAFETY: interface valide.
            let _ = unsafe { v.SetMute(m, std::ptr::null()) };
        }
    }
}

impl Default for Audio {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn lectures_reelles_sans_erreur() {
        let (_, k, _) = super::system_times();
        assert!(k > 0);
        let (pct, used, total) = super::memory();
        assert!((0.0..=100.0).contains(&pct) && used <= total);
        let s = super::Sensors::new();
        s.collect();
        let _ = (s.temperature_c(), s.gpu_percent(), s.network());
        let a = super::Audio::new();
        if let Some(v) = a.volume() {
            assert!((0.0..=1.0).contains(&v));
        }
        let _ = a.muted();
    }
}
