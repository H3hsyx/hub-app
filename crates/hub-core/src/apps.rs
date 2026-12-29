//! Logique du widget Applications (`AppList`) : liste choisie (JSON des options, même format que le C#), carrousel qui boucle.

use serde_json::Value;

/// `id` : identifiant shell:AppsFolder (programme classique ou appli du Store).
#[derive(Debug, Clone, PartialEq)]
pub struct AppEntry {
    pub name: String,
    pub id: String,
}

/// `[{"Name":…,"Id":…}]` ; entrées sans nom ou sans identifiant ignorées, liste vide si illisible.
pub fn parse(json: Option<&str>) -> Vec<AppEntry> {
    let Some(Ok(Value::Array(items))) = json.filter(|j| !j.trim().is_empty()).map(serde_json::from_str::<Value>) else { return Vec::new() };
    if items.iter().any(|i| !i.is_object()) {
        return Vec::new(); // comme le C# : un élément qui n'est pas une appli rend la liste illisible
    }
    items
        .iter()
        .filter_map(|i| {
            let (name, id) = (i.get("Name")?.as_str()?, i.get("Id")?.as_str()?);
            (!name.is_empty() && !id.is_empty()).then(|| AppEntry { name: name.into(), id: id.into() })
        })
        .collect()
}

pub fn serialize(apps: &[AppEntry]) -> String {
    let list: Vec<Value> = apps.iter().map(|a| serde_json::json!({ "Name": a.name, "Id": a.id })).collect();
    serde_json::to_string(&list).unwrap_or_else(|_| "[]".into())
}

pub fn wrap(i: i64, n: i64) -> i64 {
    if n <= 0 {
        0
    } else {
        (i % n + n) % n
    }
}

/// Place de l'appli `i` par rapport à celle du centre, la liste bouclant (-2 = deux crans à gauche).
pub fn offset(i: i64, current: i64, n: i64) -> i64 {
    let d = wrap(i - current, n);
    if d > n / 2 {
        d - n
    } else {
        d
    }
}

/// Écart au centre, échelle et opacité par rang (0 au centre, 1 et 2 de chaque côté) ; au-delà : caché.
pub const XS: [f64; 3] = [0.0, 66.0, 114.0];
pub const SCALES: [f64; 3] = [1.0, 0.66, 0.5];
pub const FADES: [f64; 3] = [1.0, 0.85, 0.5];

/// (décalage x, échelle, opacité) d'une appli au décalage `d`, pour une scène de largeur `width`.
pub fn place(d: i64, width: f64) -> (f64, f64, f64) {
    let k = if width > 0.0 { (width / 290.0).clamp(0.6, 1.25) } else { 1.0 };
    let rank = d.unsigned_abs() as usize;
    let shown = rank <= 2;
    let x = d.signum() as f64 * if shown { XS[rank] } else { XS[2] + 40.0 } * k;
    (x, if shown { SCALES[rank] } else { 0.4 }, if shown { FADES[rank] } else { 0.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liste_et_carrousel() {
        let apps = vec![AppEntry { name: "Bloc-notes".into(), id: "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App".into() }];
        assert_eq!(parse(Some(&serialize(&apps))), apps);
        assert_eq!(serialize(&apps), r#"[{"Id":"Microsoft.WindowsNotepad_8wekyb3d8bbwe!App","Name":"Bloc-notes"}]"#);
        for bad in [None, Some(""), Some("{"), Some("[1,2]"), Some(r#"[{"Name":null,"Id":null}]"#), Some(r#"[{"Name":"","Id":"x"}]"#)] {
            assert!(parse(bad).is_empty(), "{bad:?}");
        }
        for (i, c, n, e) in [(0, 0, 7, 0), (1, 0, 7, 1), (6, 0, 7, -1), (5, 0, 7, -2), (2, 6, 7, 3), (0, 2, 3, 1)] {
            assert_eq!(offset(i, c, n), e);
        }
        assert_eq!((wrap(-1, 7), wrap(7, 7), wrap(3, 0)), (6, 0, 0));
        assert_eq!(place(0, 290.0), (0.0, 1.0, 1.0));
        assert_eq!(place(-2, 290.0), (-114.0, 0.5, 0.5));
        assert_eq!(place(3, 580.0), (154.0 * 1.25, 0.4, 0.0));
    }
}
