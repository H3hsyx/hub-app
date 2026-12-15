//! Lecture tolérante de `layout.json`, comme le `LenientStringConverter` C# :
//! un nombre ou un booléen écrit à la main là où un texte est attendu devient du texte,
//! et les `null` sont remplacés au lieu de faire perdre toute la disposition.

use serde::{Deserialize, Deserializer};
use serde_json::Value;
use std::collections::BTreeMap;

fn as_text(v: Value) -> Result<Option<String>, String> {
    match v {
        Value::String(s) => Ok(Some(s)),
        Value::Number(n) => Ok(Some(n.to_string())),
        Value::Bool(b) => Ok(Some(b.to_string())),
        Value::Null => Ok(None),
        other => Err(format!("Texte attendu, trouvé {other}")),
    }
}

pub fn opt_string<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    as_text(Value::deserialize(d)?).map_err(serde::de::Error::custom)
}

/// `null` -> "" (le C# remplace ensuite par "" ou par la couleur par défaut).
pub fn string<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(opt_string(d)?.unwrap_or_default())
}

pub fn gesture_button<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(opt_string(d)?.unwrap_or_else(|| "Middle".into()))
}

pub fn quality<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(opt_string(d)?.unwrap_or_else(|| "Equilibre".into()))
}

/// Options : valeurs texte tolérantes ; une valeur `null` est ignorée.
pub fn options<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, String>, D::Error> {
    let raw: Option<BTreeMap<String, Value>> = Option::deserialize(d)?;
    let mut out = BTreeMap::new();
    for (k, v) in raw.unwrap_or_default() {
        if let Some(s) = as_text(v).map_err(serde::de::Error::custom)? {
            out.insert(k, s);
        }
    }
    Ok(out)
}

/// `null` -> valeur par défaut du type (liste vide, réglages par défaut…).
pub fn or_default<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(d: D) -> Result<T, D::Error> {
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

/// Liste ou dictionnaire contenant des `null` : ils sont retirés.
pub fn vec_skip_null<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Vec<T>, D::Error> {
    let raw: Option<Vec<Option<T>>> = Option::deserialize(d)?;
    Ok(raw.unwrap_or_default().into_iter().flatten().collect())
}

pub fn map_skip_null<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<BTreeMap<String, T>, D::Error> {
    let raw: Option<BTreeMap<String, Option<T>>> = Option::deserialize(d)?;
    Ok(raw.unwrap_or_default().into_iter().filter_map(|(k, v)| v.map(|v| (k, v))).collect())
}
