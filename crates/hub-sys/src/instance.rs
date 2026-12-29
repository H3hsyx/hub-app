//! Une seule instance du hub (mutex `Local\Hub.SingleInstance`, le même que la version C# :
//! les deux versions ne peuvent pas tourner en même temps).

use crate::wide;
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex};

pub const MUTEX_NAME: &str = r"Local\Hub.SingleInstance";
/// Après une mise à jour, l'ancien hub est en train de se fermer : on attend qu'il libère sa place (15 s au plus).
pub const TRIES_AFTER_UPDATE: u32 = 30;

/// À garder et libérer sur le fil qui l'a créée (un mutex Windows appartient à un fil).
pub struct SingleInstance(HANDLE);

impl SingleInstance {
    pub fn acquire(tries: u32) -> Option<Self> {
        Self::acquire_named(MUTEX_NAME, tries)
    }

    pub fn acquire_named(name: &str, tries: u32) -> Option<Self> {
        let n = wide(name);
        let tries = tries.max(1);
        for i in 0..tries {
            // SAFETY: nom valide ; le handle est fermé dans Drop ou tout de suite s'il appartient à un autre.
            unsafe {
                let h = CreateMutexW(std::ptr::null(), 1, n.as_ptr());
                if !h.is_null() && GetLastError() != ERROR_ALREADY_EXISTS {
                    return Some(SingleInstance(h));
                }
                if !h.is_null() {
                    CloseHandle(h);
                }
            }
            if i + 1 < tries {
                std::thread::sleep(Duration::from_millis(500));
            }
        }
        None
    }
}

impl Drop for SingleInstance {
    /// Libère tout de suite la place pour le hub mis à jour.
    fn drop(&mut self) {
        // SAFETY: handle possédé par cette structure.
        unsafe {
            ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}
