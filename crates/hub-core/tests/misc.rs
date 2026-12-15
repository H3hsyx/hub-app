//! Port de UpdateInfoTests.cs, TextStyleTests (résolution), ReviewFixTests (couleurs, gras), Secret (DPAPI).
use hub_core::color::{parse_color, Color};
use hub_core::layout::TextStyle;
use hub_core::secret::{protect, unprotect};
use hub_core::text_style::{bold_off, resolve, weight, TextDefaults};
use hub_core::update::{is_newer, parse_sha256, UpdateInfo, Version};

const BASE: &str = "https://github.com/H3hsyx/hub-app/releases/download/v1.2.0/";

fn release(tag: &str, exe: &str, sha: &str) -> String {
    format!(
        r#"{{"tag_name":"{tag}","body":"Nouveau widget","assets":[{{"name":"Hub.exe","browser_download_url":"{exe}"}},{{"name":"Hub.exe.sha256","browser_download_url":"{sha}"}}]}}"#
    )
}

#[test]
fn release_valide() {
    let i = UpdateInfo::parse(&release("v1.2.0", &format!("{BASE}Hub.exe"), &format!("{BASE}Hub.exe.sha256"))).unwrap();
    assert_eq!(i.version, Version::new(1, 2, 0));
    assert_eq!(i.notes, "Nouveau widget");
    assert!(i.exe_url.ends_with("/Hub.exe"));
}

#[test]
fn fichier_hors_du_depot_refuse() {
    assert!(UpdateInfo::parse(&release("v9.0.0", "https://exemple.com/Hub.exe", &format!("{BASE}Hub.exe.sha256"))).is_none());
}

#[test]
fn reponse_invalide_none() {
    for j in ["{}", "pas du json", r#"{"tag_name":"version-beta","assets":[]}"#] {
        assert!(UpdateInfo::parse(j).is_none(), "{j}");
    }
}

#[test]
fn plus_recente() {
    for (inst, last, exp) in [("1.0.0", "1.0.1", true), ("1.0.0", "1.0", false), ("1.2.0", "1.1.9", false), ("1.0.0.0", "1.0.0", false)] {
        assert_eq!(is_newer(&Version::parse(inst).unwrap(), &Version::parse(last).unwrap()), exp, "{inst} -> {last}");
    }
}

#[test]
fn empreinte() {
    let hash = format!("{}B", "a".repeat(63));
    assert_eq!(parse_sha256(&format!("{hash}  Hub.exe\n")), Some(hash.to_lowercase()));
    assert_eq!(parse_sha256("trop court"), None);
    assert_eq!(parse_sha256(&"z".repeat(64)), None);
}

const D: TextDefaults = TextDefaults { size: 14.0, weight: weight::LIGHT, opacity: 0.8, upper: false };

#[test]
fn resolve_sans_style_defauts() {
    let r = resolve(&D, None);
    assert_eq!(
        (r.size, r.weight, r.opacity, r.font.as_str(), r.color, r.visible, r.upper),
        (14.0, weight::LIGHT, 0.8, "Segoe UI", Color::WHITE, true, false)
    );
}

#[test]
fn resolve_surcharges() {
    let s = TextStyle {
        font: Some("Consolas".into()),
        size: Some(40.0),
        bold: Some(true),
        italic: Some(true),
        underline: Some(true),
        upper: Some(true),
        color: Some("#FF0000".into()),
        opacity: Some(0.5),
        visible: Some(false),
    };
    let r = resolve(&D, Some(&s));
    assert_eq!((r.font.as_str(), r.size, r.weight, r.italic, r.underline, r.upper), ("Consolas", 40.0, weight::BOLD, true, true, true));
    assert_eq!((r.color, r.opacity, r.visible), (Color::rgb(255, 0, 0), 0.5, false));
    assert_eq!(resolve(&D, Some(&TextStyle { bold: Some(false), ..Default::default() })).weight, weight::NORMAL);
}

#[test]
fn resolve_valeurs_invalides() {
    let r = |s: TextStyle| resolve(&D, Some(&s));
    assert_eq!(r(TextStyle { size: Some(500.0), ..Default::default() }).size, 14.0);
    assert_eq!(r(TextStyle { size: Some(2.0), ..Default::default() }).size, 14.0);
    assert_eq!(r(TextStyle { color: Some("bleu".into()), ..Default::default() }).color, Color::WHITE);
    assert_eq!(r(TextStyle { opacity: Some(0.0), ..Default::default() }).opacity, 0.2);
    assert_eq!(r(TextStyle { font: Some("  ".into()), ..Default::default() }).font, "Segoe UI");
}

#[test]
fn couleurs_comme_wpf() {
    for bad in ["sc#1", "sc#", "#12", "", "bleu", "#GGGGGG", "é"] {
        assert_eq!(parse_color(bad), None, "{bad}");
    }
    assert_eq!(parse_color("#3FA9F5"), Some(Color::rgb(0x3F, 0xA9, 0xF5)));
    assert_eq!(parse_color("#80FF0000"), Some(Color::argb(0x80, 0xFF, 0, 0)));
    assert_eq!(parse_color("#F00"), Some(Color::rgb(255, 0, 0)));
    assert_eq!(parse_color("#8F00"), Some(Color::argb(0x88, 255, 0, 0)));
    assert_eq!(parse_color(" white "), Some(Color::WHITE));
    assert_eq!(parse_color("CornflowerBlue"), Some(Color::rgb(0x64, 0x95, 0xED)));
    assert_eq!(parse_color("Transparent"), Some(Color::argb(0, 255, 255, 255)));
    assert_eq!(parse_color("sc#1,1,0,0"), Some(Color::rgb(255, 0, 0)));
    assert_eq!(parse_color("sc#0.5,0.5,0.5"), Some(Color::rgb(188, 188, 188)));
}

#[test]
fn gras_desactive_revient_a_l_epaisseur_d_origine() {
    assert_eq!(bold_off(weight::LIGHT), None);
    assert_eq!(bold_off(weight::SEMI_BOLD), None);
    assert_eq!(bold_off(weight::BOLD), Some(false));
}

#[test]
fn secret_aller_retour_et_illisible() {
    let enc = protect("code-twitch-é");
    assert!(enc.starts_with("dpapi:"));
    assert_eq!(unprotect(Some(&enc)), "code-twitch-é");
    assert_eq!(protect(""), "");
    assert_eq!(unprotect(None), "");
    assert_eq!(unprotect(Some("en clair")), "");
    assert_eq!(unprotect(Some("dpapi:pas-du-base64!")), "");
    assert_eq!(unprotect(Some("dpapi:AQAAANCMnd8BFdERjHoAwE/Cl+sBAAAA")), ""); // chiffré ailleurs / tronqué
}

/// Secret chiffré par .NET (même appel DPAPI que `Secret.cs`) relu par Rust, et inversement.
#[test]
fn secret_compatible_avec_dotnet_dans_les_deux_sens() {
    let ps = |script: &str| {
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &format!("Add-Type -AssemblyName System.Security; {script}")])
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    let from_dotnet = ps("[Convert]::ToBase64String([Security.Cryptography.ProtectedData]::Protect([Text.Encoding]::UTF8.GetBytes('jeton-123'), $null, 'CurrentUser'))");
    assert_eq!(unprotect(Some(&format!("dpapi:{from_dotnet}"))), "jeton-123");

    let from_rust = protect("jeton-456").trim_start_matches("dpapi:").to_owned();
    let back = ps(&format!("[Text.Encoding]::UTF8.GetString([Security.Cryptography.ProtectedData]::Unprotect([Convert]::FromBase64String('{from_rust}'), $null, 'CurrentUser'))"));
    assert_eq!(back, "jeton-456");
}
