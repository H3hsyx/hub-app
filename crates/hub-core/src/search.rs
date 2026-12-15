//! Recherche insensible à la casse et aux accents (`WidgetPicker.Fold` : « meteo » trouve « Météo »).

/// Lettre sans accent (alphabet latin, ce qu'utilisent les noms du hub), en minuscule.
// shortcut: table des lettres latines accentuées au lieu de la décomposition Unicode complète ; suffit aux noms du catalogue
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            c => c,
        })
        .collect()
}

pub fn matches(name: &str, query: &str) -> bool {
    fold(name).contains(&fold(query.trim()))
}
