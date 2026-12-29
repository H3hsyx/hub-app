//! Sites favoris (`SiteList`) : liste du widget (JSON des options, même format que le C#), adresses http(s) seulement.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct SiteEntry {
    pub name: String,
    pub url: String,
}

/// Adresse web utilisable (https ajouté si absent) ; `None` si ce n'est pas une adresse http(s)
/// (pas de « javascript: » ni de « file: » qui ouvriraient autre chose qu'un site).
pub fn normalize_url(input: &str) -> Option<String> {
    let s = input.trim();
    if s.is_empty() || s.contains(' ') {
        return None;
    }
    let s = if s.contains("://") { s.to_owned() } else { format!("https://{s}") };
    let (scheme, rest) = s.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    let host_port = authority.rsplit('@').next()?;
    let (host, port) = match host_port.rsplit_once(':') {
        Some((h, p)) if !h.contains(']') || h.ends_with(']') => (h, Some(p)),
        _ => (host_port, None),
    };
    if let Some(p) = port {
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) || p.parse::<u32>().map_or(true, |n| n > 65535) {
            return None;
        }
    }
    if !host.contains('.') || host.starts_with('.') || host.chars().any(|c| c.is_whitespace() || "<>\"{}|\\^`".contains(c)) {
        return None;
    }
    let host = host.to_lowercase();
    let port = match (port, scheme.as_str()) {
        (Some("80"), "http") | (Some("443"), "https") | (None, _) => String::new(),
        (Some(p), _) => format!(":{p}"),
    };
    let tail = if tail.is_empty() || tail.starts_with(['?', '#']) { format!("/{tail}") } else { tail.to_owned() };
    Some(format!("{scheme}://{host}{port}{tail}"))
}

/// `[{"Name":…,"Url":…}]` ; les entrées sans adresse valable sont ignorées, liste vide si illisible.
pub fn parse(json: Option<&str>) -> Vec<SiteEntry> {
    let Some(Ok(Value::Array(items))) = json.filter(|j| !j.trim().is_empty()).map(serde_json::from_str::<Value>) else { return Vec::new() };
    if items.iter().any(|i| !i.is_object()) {
        return Vec::new();
    }
    items
        .iter()
        .filter_map(|i| {
            let (name, url) = (i.get("Name")?.as_str()?, i.get("Url")?.as_str()?);
            normalize_url(url)?;
            Some(SiteEntry { name: name.into(), url: url.into() })
        })
        .collect()
}

/// Liste gardée dans les options (seulement les adresses valables, comme `Save` du C#).
pub fn serialize(sites: &[SiteEntry]) -> String {
    let list: Vec<Value> =
        sites.iter().filter(|s| normalize_url(&s.url).is_some()).map(|s| serde_json::json!({ "Name": s.name, "Url": s.url })).collect();
    serde_json::to_string(&list).unwrap_or_else(|_| "[]".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresses_et_liste() {
        let sites = vec![SiteEntry { name: "YouTube".into(), url: "https://youtube.com".into() }];
        assert_eq!(parse(Some(&serialize(&sites))), sites);
        for bad in [None, Some("{"), Some(r#"[{"Name":"x","Url":null}]"#), Some(r#"[{"Name":"x","Url":"javascript:alert(1)"}]"#)] {
            assert!(parse(bad).is_empty(), "{bad:?}");
        }
        for (i, e) in [
            ("youtube.com", "https://youtube.com/"),
            ("  https://www.twitch.tv/  ", "https://www.twitch.tv/"),
            ("http://10.0.0.1", "http://10.0.0.1/"),
        ] {
            assert_eq!(normalize_url(i).as_deref(), Some(e), "{i}");
        }
        for bad in ["", "javascript:alert(1)", "file:///C:/Windows", "pas une adresse", "https://"] {
            assert_eq!(normalize_url(bad), None, "{bad}");
        }
        assert_eq!(normalize_url("Example.com:8080/a?b").as_deref(), Some("https://example.com:8080/a?b"));
    }
}
