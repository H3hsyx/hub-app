//! Port de HotkeyTests, FixTests (raccourci, plein écran, démarrage auto, désinstallation), ToastTests, MouseHookTests ;
//! plus l'instance unique, l'empreinte SHA-256 et le retour arrière après une mise à jour ratée.
use hub_core::primitives::rect;
use hub_sys::hotkey::{parse, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN};
use hub_sys::instance::SingleInstance;
use hub_sys::mouse_hook::{HookButton, MouseHook};
use hub_sys::native::is_fullscreen;
use hub_sys::rollback::{decide, on_start_with, Decision};
use hub_sys::{autostart, sha256, toast, uninstall};
use std::fs;
use std::time::{Duration, Instant};

#[test]
fn raccourci_win_alt_h() {
    assert_eq!(parse("Win+Alt+H"), Some((MOD_WIN | MOD_ALT, 0x48)));
}

#[test]
fn raccourci_espaces_et_casse() {
    assert_eq!(parse(" ctrl + Maj + f1 "), Some((MOD_CONTROL | MOD_SHIFT, 0x70)));
}

#[test]
fn raccourci_chiffre_touche_chiffre() {
    assert_eq!(parse("Win+Alt+1"), Some((MOD_WIN | MOD_ALT, 0x31)));
    assert_eq!(parse("Ctrl+D5"), Some((MOD_CONTROL, 0x35)));
    assert_eq!(parse("Ctrl+NumPad3"), Some((MOD_CONTROL, 0x63)));
    assert_eq!(parse("Ctrl+Space"), Some((MOD_CONTROL, 0x20)));
}

#[test]
fn raccourci_invalide_none() {
    for t in ["H", "Win+Alt", "Win+H+J", "Win+Truc", "", "Win+12"] {
        assert_eq!(parse(t), None, "{t}");
    }
}

#[test]
fn plein_ecran() {
    let screen = rect(0.0, 0.0, 1920.0, 1080.0);
    for (r, cls, expected) in [
        (rect(0.0, 0.0, 1920.0, 1080.0), "Chrome_WidgetWin_1", true), // vidéo plein écran, jeu sans bordure
        (rect(-8.0, -8.0, 1936.0, 1096.0), "UnityWndClass", true),    // dépasse un peu les bords
        (rect(0.0, 0.0, 1920.0, 1040.0), "Chrome_WidgetWin_1", false), // fenêtre agrandie : la barre reste visible
        (rect(0.0, 0.0, 1920.0, 1080.0), "Progman", false),           // le bureau n'est pas du plein écran
        (rect(0.0, 0.0, 1920.0, 1080.0), "WorkerW", false),
    ] {
        assert_eq!(is_fullscreen(r, screen, cls), expected, "{cls} {r:?}");
    }
}

#[test]
fn demarrage_auto_commande_entre_guillemets() {
    assert_eq!(autostart::command(r"C:\Program Files\Hub\Hub.exe"), r#""C:\Program Files\Hub\Hub.exe""#);
}

#[test]
fn desinstallation_attend_la_fermeture_puis_efface() {
    let cmd = uninstall::cleanup_command(Some(r"C:\Mes Programmes\Hub.exe"), Some(r"C:\Users\x\AppData\Roaming\Hub")).unwrap();
    assert!(cmd.starts_with("/c ping -n 3 127.0.0.1 >nul & "));
    assert!(cmd.contains(r#"del /f /q "C:\Mes Programmes\Hub.exe""#));
    assert!(cmd.contains(r#"rmdir /s /q "C:\Users\x\AppData\Roaming\Hub""#));
    assert_eq!(uninstall::cleanup_command(None, None), None);
}

#[test]
fn notification_xml_echappe_et_accepte_par_windows() {
    let xml = toast::xml("A & <B>", "corps \"x\"");
    assert!(xml.contains("A &amp; &lt;B&gt;"));
    let doc = toast::parse(&xml).expect("XML refusé par Windows");
    let texts = doc.GetElementsByTagName(&"text".into()).unwrap();
    assert_eq!(texts.Length().unwrap(), 2);
    assert_eq!(texts.Item(0).unwrap().InnerText().unwrap(), "A & <B>");
    assert_eq!(texts.Item(1).unwrap().InnerText().unwrap(), "corps \"x\"");
}

#[test]
fn crochet_installe_sur_son_fil_et_s_arrete_proprement() {
    let hook = MouseHook::new(HookButton::Middle, Box::new(|_, _| false), Box::new(|_, _| false)); // ne retient rien
    assert!(hook.installed());
    let t = Instant::now();
    drop(hook);
    assert!(t.elapsed() < Duration::from_secs(3), "l'arrêt ne doit pas bloquer");
}

#[test]
fn bouton_du_geste_lu_dans_le_profil() {
    assert_eq!(HookButton::from_setting("Middle"), HookButton::Middle);
    assert_eq!(HookButton::from_setting("Right"), HookButton::Right);
    assert_eq!(HookButton::from_setting(""), HookButton::Middle);
}

#[test]
fn une_seule_instance() {
    let name = format!(r"Local\Hub.Test.{}", std::process::id());
    let first = SingleInstance::acquire_named(&name, 1).expect("première instance");
    assert!(SingleInstance::acquire_named(&name, 1).is_none(), "deuxième refusée");
    drop(first);
    assert!(SingleInstance::acquire_named(&name, 1).is_some(), "place libérée");
}

#[test]
fn instance_apres_mise_a_jour_attend_que_l_ancienne_se_ferme() {
    let name = format!(r"Local\Hub.Test.Maj.{}", std::process::id());
    let (tx, rx) = std::sync::mpsc::channel();
    let n = name.clone();
    let old = std::thread::spawn(move || {
        let held = SingleInstance::acquire_named(&n, 1).unwrap(); // l'ancien hub
        tx.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(1200));
        drop(held); // il se ferme
    });
    rx.recv().unwrap();
    assert!(SingleInstance::acquire_named(&name, 6).is_some(), "le nouveau hub prend la place après la fermeture");
    old.join().unwrap();
}

#[test]
fn empreinte_sha256() {
    assert_eq!(sha256::hex(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(sha256::hex(b"").unwrap(), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
}

#[test]
fn decision_de_retour_arriere() {
    assert_eq!(decide(false, None, true), Decision::Normal); // pas d'ancienne version
    assert_eq!(decide(true, None, false), Decision::Normal); // .old oublié, pas de mise à jour en cours
    assert_eq!(decide(true, None, true), Decision::Trial(1)); // lancé par la mise à jour (C# ou Rust)
    assert_eq!(decide(true, Some(2), false), Decision::Trial(3));
    assert_eq!(decide(true, Some(3), false), Decision::Rollback); // 4e démarrage sans validation
}

struct Dir(std::path::PathBuf);
impl Dir {
    fn new(tag: &str) -> Self {
        let d = std::env::temp_dir().join(format!("hub-sys-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn mise_a_jour_qui_plante_l_ancienne_version_revient() {
    let d = Dir::new("plante");
    let exe = d.0.join("Hub.exe");
    fs::write(&exe, "nouvelle").unwrap();
    fs::write(d.0.join("Hub.exe.old"), "ancienne").unwrap();

    assert_eq!(on_start_with(&exe, true, false), Decision::Trial(1)); // lancé par la mise à jour, puis plante
    assert_eq!(on_start_with(&exe, false, false), Decision::Trial(2));
    assert_eq!(on_start_with(&exe, false, false), Decision::Trial(3));
    assert_eq!(on_start_with(&exe, false, false), Decision::Rollback);

    assert_eq!(fs::read_to_string(&exe).unwrap(), "ancienne");
    assert_eq!(fs::read_to_string(d.0.join("Hub.exe.echec")).unwrap(), "nouvelle");
    assert!(!d.0.join("Hub.exe.old").exists() && !d.0.join("Hub.exe.essai").exists());
    assert_eq!(on_start_with(&exe, false, false), Decision::Normal); // l'ancienne démarre normalement
}

#[test]
fn mise_a_jour_qui_fonctionne_l_ancienne_est_effacee() {
    let d = Dir::new("ok");
    let exe = d.0.join("Hub.exe");
    fs::write(&exe, "nouvelle").unwrap();
    fs::write(d.0.join("Hub.exe.old"), "ancienne").unwrap();
    assert_eq!(on_start_with(&exe, true, false), Decision::Trial(1));
    assert!(hub_sys::rollback::in_trial(&exe));
    hub_sys::rollback::confirm(&exe); // 60 s sans problème
    assert!(!d.0.join("Hub.exe.old").exists() && !d.0.join("Hub.exe.essai").exists());
    assert_eq!(fs::read_to_string(&exe).unwrap(), "nouvelle");
    assert_eq!(on_start_with(&exe, false, false), Decision::Normal);
}
