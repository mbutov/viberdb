//! Words of a text, their forms and typos (spec 005 FR-008, FR-015, FR-018, research R5-R7): words are runs
//! of letters, digits and `_`; a Cyrillic word is stemmed by the Russian Snowball rules, a Latin one by the
//! English rules, anything else stays whole; a typo is a Levenshtein distance within a threshold.

use rust_stemmers::{Algorithm, Stemmer};

/// Whether a character is a part of a word (FR-008).
pub fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The words of a (folded) text.
pub fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !is_word_char(c)).filter(|w| !w.is_empty())
}

/// The stems of words by their script.
pub struct Stems {
    russian: Stemmer,
    english: Stemmer,
}

impl Stems {
    pub fn new() -> Stems {
        Stems { russian: Stemmer::create(Algorithm::Russian), english: Stemmer::create(Algorithm::English) }
    }

    /// The stem of a folded word; a word that is neither Cyrillic nor Latin is its own stem.
    pub fn stem(&self, word: &str) -> String {
        if word.chars().any(|c| matches!(c, 'а'..='я' | 'ё')) {
            self.russian.stem(word).into_owned()
        } else if word.chars().any(|c| c.is_ascii_alphabetic()) {
            self.english.stem(word).into_owned()
        } else {
            word.to_string()
        }
    }
}

/// A part of a stem every form of the word contains: the Russian rules only cut endings, the English ones
/// may also turn the last letter (happy -> happi).
pub fn stem_prefix(stem: &str) -> &str {
    match stem.char_indices().last() {
        Some((i, _)) if stem.chars().any(|c| c.is_ascii_alphabetic()) && i > 0 => &stem[..i],
        _ => stem,
    }
}

/// The typos allowed in a word of the query: none up to 3 letters, 1 up to 7, then 2 (FR-018).
pub fn typos(word: &str) -> usize {
    match word.chars().count() {
        0..=3 => 0,
        4..=7 => 1,
        _ => 2,
    }
}

/// Whether two words are within `max` edits of each other (Levenshtein, by characters). Words of up to
/// SHORT characters are compared without allocating: a search compares every word of every message.
pub fn within(a: &str, b: &str, max: usize) -> bool {
    const SHORT: usize = 48;
    let (la, lb) = (a.chars().count(), b.chars().count());
    if la.abs_diff(lb) > max {
        return false;
    }
    if max == 0 {
        return a == b;
    }
    if la > SHORT || lb > SHORT {
        let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
        return levenshtein_within(&a, &b, max, &mut vec![0; b.len() + 1]);
    }
    let mut ca = ['\0'; SHORT];
    let mut cb = ['\0'; SHORT];
    a.chars().zip(ca.iter_mut()).for_each(|(c, slot)| *slot = c);
    b.chars().zip(cb.iter_mut()).for_each(|(c, slot)| *slot = c);
    levenshtein_within(&ca[..la], &cb[..lb], max, &mut [0; SHORT + 1][..=lb])
}

/// The edit distance of `a` and `b` is at most `max`; `row` holds `b.len() + 1` cells.
fn levenshtein_within(a: &[char], b: &[char], max: usize, row: &mut [usize]) -> bool {
    for (j, cell) in row.iter_mut().enumerate() {
        *cell = j;
    }
    for (i, ca) in a.iter().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        let mut least = row[0];
        for (j, cb) in b.iter().enumerate() {
            let next = (row[j + 1] + 1).min(row[j] + 1).min(prev + usize::from(ca != cb));
            prev = row[j + 1];
            row[j + 1] = next;
            least = least.min(next);
        }
        if least > max {
            return false;
        }
    }
    row[b.len()] <= max
}

/// Whether `want` (one test per word of the query) holds for consecutive words of the text.
pub fn consecutive<T>(text: &str, want: &[T], test: impl Fn(&T, &str) -> bool) -> bool {
    let words: Vec<&str> = words(text).collect();
    !want.is_empty() && words.windows(want.len()).any(|w| want.iter().zip(w).all(|(q, t)| test(q, t)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stems_of_forms() {
        let s = Stems::new();
        let same = |a: &str, b: &str| s.stem(a) == s.stem(b);
        // FR-015: forms of Russian and English words; ё is folded to е before stemming
        for (a, b) in [
            ("счет", "счета"),
            ("счет", "счету"),
            ("счет", "счетом"),
            ("договор", "договора"),
            ("встреча", "встречи"),
            ("писать", "писал"),
            ("invoice", "invoices"),
            ("meeting", "meetings"),
        ] {
            assert!(same(a, b), "{a} / {b}");
        }
        assert!(!same("счет", "счастье"));
        assert_eq!(s.stem("2025"), "2025");
        for w in ["счетом", "happy", "running"] {
            let stem = s.stem(w);
            assert!(w.contains(stem_prefix(&stem)), "{w} {stem}");
        }
    }

    #[test]
    fn typos_by_levenshtein() {
        assert!(within("гараж", "гаражь", 1) && within("гараж", "гарож", 1) && !within("гараж", "гриж", 1));
        assert!(within("кот", "кот", 0) && !within("кот", "кит", 0));
        assert!(within("квартира", "кваритра", 2) && !within("квартира", "картина", 1));
        assert_eq!((typos("кот"), typos("гараж"), typos("квартира")), (0, 1, 2));
    }

    #[test]
    fn consecutive_words() {
        let eq = |q: &&str, w: &str| *q == w;
        assert!(consecutive("да, давай за 300!", &["за", "300"], eq));
        assert!(!consecutive("за давай 300", &["за", "300"], eq));
        assert_eq!(words("кот_1 пришёл, и всё").collect::<Vec<_>>(), ["кот_1", "пришёл", "и", "всё"]);
    }
}
