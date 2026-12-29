//! Édition d'un champ de texte (`TextBox` WPF) : curseur, sélection, mots, lignes, collage. Positions en caractères.
//! Une zone sur plusieurs lignes (`AcceptsReturn`) garde des fins de ligne « \n ».

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Edit {
    pub text: String,
    pub caret: usize,
    /// autre bout de la sélection (Maj + flèches, glisser, Ctrl+A)
    pub anchor: Option<usize>,
    pub multiline: bool,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Edit {
    pub fn new(text: &str, multiline: bool) -> Self {
        let text = if multiline { text.replace("\r\n", "\n").replace('\r', "\n") } else { text.to_owned() };
        let caret = text.chars().count();
        Edit { text, caret, anchor: None, multiline }
    }

    fn len(&self) -> usize {
        self.text.chars().count()
    }

    fn byte(&self, i: usize) -> usize {
        self.text.char_indices().nth(i).map_or(self.text.len(), |(b, _)| b)
    }

    fn chars(&self) -> Vec<char> {
        self.text.chars().collect()
    }

    /// Sélection non vide (début, fin).
    pub fn selection(&self) -> Option<(usize, usize)> {
        let a = self.anchor?;
        (a != self.caret).then(|| (a.min(self.caret), a.max(self.caret)))
    }

    pub fn selected_text(&self) -> String {
        self.selection().map_or_else(String::new, |(s, e)| self.text.chars().skip(s).take(e - s).collect())
    }

    fn remove_selection(&mut self) -> bool {
        let Some((s, e)) = self.selection() else {
            self.anchor = None;
            return false;
        };
        let (bs, be) = (self.byte(s), self.byte(e));
        self.text.replace_range(bs..be, "");
        (self.caret, self.anchor) = (s, None);
        true
    }

    /// Saisie ou collage : remplace la sélection. Une ligne seule garde la première ligne collée (comme WPF).
    pub fn insert(&mut self, s: &str) {
        let s = if self.multiline {
            s.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            s.split(['\r', '\n']).next().unwrap_or("").to_owned()
        };
        let s: String = s.chars().filter(|c| !c.is_control() || (*c == '\n' && self.multiline)).collect();
        self.remove_selection();
        let b = self.byte(self.caret);
        self.text.insert_str(b, &s);
        self.caret += s.chars().count();
    }

    /// Insère tel quel (tabulation d'un champ qui l'accepte), en remplaçant la sélection.
    pub fn insert_raw(&mut self, s: &str) {
        self.remove_selection();
        let b = self.byte(self.caret);
        self.text.insert_str(b, s);
        self.caret += s.chars().count();
    }

    /// Début du mot précédent (Ctrl+←) et fin du mot suivant (Ctrl+→), espaces sautés comme WPF.
    fn word_left(&self, from: usize) -> usize {
        let c = self.chars();
        let mut i = from;
        while i > 0 && c[i - 1].is_whitespace() {
            i -= 1;
        }
        if i > 0 && is_word(c[i - 1]) {
            while i > 0 && is_word(c[i - 1]) {
                i -= 1;
            }
        } else {
            i = i.saturating_sub(1);
        }
        i
    }

    fn word_right(&self, from: usize) -> usize {
        let c = self.chars();
        let mut i = from;
        if i < c.len() && is_word(c[i]) {
            while i < c.len() && is_word(c[i]) {
                i += 1;
            }
        } else if i < c.len() && !c[i].is_whitespace() {
            i += 1;
        }
        while i < c.len() && c[i].is_whitespace() && c[i] != '\n' {
            i += 1;
        }
        i
    }

    pub fn backspace(&mut self, word: bool) {
        if self.remove_selection() || self.caret == 0 {
            return;
        }
        let start = if word { self.word_left(self.caret) } else { self.caret - 1 };
        let (bs, be) = (self.byte(start), self.byte(self.caret));
        self.text.replace_range(bs..be, "");
        self.caret = start;
    }

    pub fn delete(&mut self, word: bool) {
        if self.remove_selection() || self.caret >= self.len() {
            return;
        }
        let end = if word { self.word_right(self.caret) } else { self.caret + 1 };
        let (bs, be) = (self.byte(self.caret), self.byte(end));
        self.text.replace_range(bs..be, "");
    }

    /// Place le curseur ; `extend` : agrandit la sélection (Maj).
    pub fn move_to(&mut self, i: usize, extend: bool) {
        let i = i.min(self.len());
        if extend {
            self.anchor.get_or_insert(self.caret);
        } else {
            self.anchor = None;
        }
        self.caret = i;
    }

    pub fn left(&mut self, extend: bool, word: bool) {
        let to = match (self.selection(), extend, word) {
            (Some((s, _)), false, false) => s, // flèche sans Maj : au début de la sélection
            (_, _, true) => self.word_left(self.caret),
            _ => self.caret.saturating_sub(1),
        };
        self.move_to(to, extend);
    }

    pub fn right(&mut self, extend: bool, word: bool) {
        let to = match (self.selection(), extend, word) {
            (Some((_, e)), false, false) => e,
            (_, _, true) => self.word_right(self.caret),
            _ => self.caret + 1,
        };
        self.move_to(to, extend);
    }

    /// (ligne, colonne) d'une position.
    pub fn line_col(&self, i: usize) -> (usize, usize) {
        let before: Vec<char> = self.text.chars().take(i).collect();
        let line = before.iter().filter(|c| **c == '\n').count();
        let col = before.iter().rev().take_while(|c| **c != '\n').count();
        (line, col)
    }

    fn line_start(&self, line: usize) -> usize {
        let c = self.chars();
        let mut l = 0;
        for (i, ch) in c.iter().enumerate() {
            if l == line {
                return i;
            }
            if *ch == '\n' {
                l += 1;
            }
        }
        if l == line {
            c.len()
        } else {
            usize::MAX
        }
    }

    fn line_len(&self, line: usize) -> usize {
        self.text.split('\n').nth(line).map_or(0, |l| l.chars().count())
    }

    /// Début (Ctrl : du texte) et fin de ligne.
    pub fn home(&mut self, extend: bool, all: bool) {
        let to = if all { 0 } else { self.line_start(self.line_col(self.caret).0) };
        self.move_to(to, extend);
    }

    pub fn end(&mut self, extend: bool, all: bool) {
        let (line, _) = self.line_col(self.caret);
        let to = if all { self.len() } else { self.line_start(line) + self.line_len(line) };
        self.move_to(to, extend);
    }

    /// Ligne du dessus (-1) ou du dessous (+1), même colonne si possible.
    pub fn vertical(&mut self, delta: i32, extend: bool) {
        let (line, col) = self.line_col(self.caret);
        let count = self.text.split('\n').count();
        let target = line as i64 + delta as i64;
        let to = if target < 0 {
            0
        } else if target as usize >= count {
            self.len()
        } else {
            let t = target as usize;
            self.line_start(t) + col.min(self.line_len(t))
        };
        self.move_to(to, extend);
    }

    pub fn select_all(&mut self) {
        (self.anchor, self.caret) = (Some(0), self.len());
    }

    /// Mot sous une position (double-clic).
    pub fn select_word(&mut self, i: usize) {
        let c = self.chars();
        let i = i.min(c.len());
        let probe = if i < c.len() { i } else { i.saturating_sub(1) };
        if c.is_empty() {
            return;
        }
        let word = is_word(c[probe]);
        let same = |ch: char| if word { is_word(ch) } else { !is_word(ch) && ch != '\n' };
        let (mut s, mut e) = (probe, probe);
        while s > 0 && same(c[s - 1]) {
            s -= 1;
        }
        while e < c.len() && same(c[e]) {
            e += 1;
        }
        // WPF prend aussi les espaces qui suivent le mot
        while e < c.len() && c[e] == ' ' && word {
            e += 1;
        }
        (self.anchor, self.caret) = (Some(s), e);
    }
}

#[cfg(test)]
mod tests {
    use super::Edit;

    #[test]
    fn saisie_selection_et_collage() {
        let mut e = Edit::new("abc def", false);
        e.left(true, true);
        assert_eq!(e.selected_text(), "def");
        e.insert("x\ny");
        assert_eq!((e.text.as_str(), e.caret), ("abc x", 5));
        e.backspace(true);
        assert_eq!(e.text, "abc ");
        e.home(false, false);
        e.delete(false);
        assert_eq!(e.text, "bc ");
        e.select_all();
        e.insert("é");
        assert_eq!((e.text.as_str(), e.caret), ("é", 1));
        e.select_word(0);
        assert_eq!(e.selected_text(), "é");
        e.right(false, false);
        assert_eq!((e.caret, e.selection()), (1, None));
    }

    #[test]
    fn plusieurs_lignes() {
        let mut e = Edit::new("@un\r\n@deux-long\n@x", true);
        assert_eq!(e.text, "@un\n@deux-long\n@x");
        e.move_to(2, false);
        e.vertical(1, false);
        assert_eq!(e.line_col(e.caret), (1, 2));
        e.end(false, false);
        assert_eq!(e.caret, 14);
        e.vertical(1, false);
        assert_eq!(e.line_col(e.caret), (2, 2));
        e.vertical(1, false);
        assert_eq!(e.caret, e.text.chars().count());
        e.insert("\r\n@trois");
        assert!(e.text.ends_with("@x\n@trois"));
        e.home(true, true);
        assert_eq!(e.selection(), Some((0, e.text.chars().count())));
    }
}
