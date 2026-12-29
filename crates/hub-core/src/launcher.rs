//! Clés compatibles avec les options du lanceur WPF.
pub fn keys(raw: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    for key in serde_json::from_str::<Vec<String>>(raw.unwrap_or("")).unwrap_or_default() {
        if !key.is_empty() && !out.contains(&key) {
            out.push(key);
        }
    }
    out
}
pub fn update(list: &mut Vec<String>, key: &str, recent: bool) -> String {
    let had = list.iter().any(|k| k == key);
    list.retain(|k| k != key);
    if recent {
        list.insert(0, key.into());
        list.truncate(8)
    } else if !had {
        list.push(key.into())
    }
    serde_json::to_string(list).expect("liste de chaînes")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_and_duplicate_keys() {
        assert!(keys(Some("oops")).is_empty());
        assert_eq!(keys(Some(r#"["a","","a","b"]"#)), ["a", "b"]);
    }
    #[test]
    fn recent_first() {
        let mut v = vec![];
        for i in 0..10 {
            update(&mut v, &i.to_string(), true);
        }
        update(&mut v, "7", true);
        assert_eq!(v, ["7", "9", "8", "6", "5", "4", "3", "2"]);
    }
    #[test]
    fn favorite_roundtrip() {
        let mut v = vec![];
        let s = update(&mut v, "site:https://example.org", false);
        assert_eq!(keys(Some(&s)), v);
        assert_eq!(update(&mut v, "site:https://example.org", false), "[]");
    }
}
