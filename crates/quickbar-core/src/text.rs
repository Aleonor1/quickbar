//! Text folding: the one normal form every query and target is matched in.

use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

/// Lowercases `text`, removes diacritics (Unicode NFD without combining
/// marks), and maps the letters that do not decompose (`ß`, `æ`, `ø`, `ł`,
/// `đ`) to their plain spelling, so "Școală" and "scoala" compare equal.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.to_lowercase().nfd().filter(|c| !is_combining_mark(*c)) {
        // ș ş ț ţ decompose into s or t plus a mark, so NFD already folds them.
        match c {
            'ß' => out.push_str("ss"),
            'æ' => out.push_str("ae"),
            'ø' => out.push('o'),
            'ł' => out.push('l'),
            'đ' => out.push('d'),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::fold;

    #[test]
    fn folds_romanian_diacritics_in_both_cases() {
        assert_eq!(fold("Școală ȚARĂ Ăă îÎ âÂ şţ"), "scoala tara aa ii aa st");
    }

    #[test]
    fn folds_any_latin_text() {
        assert_eq!(fold("Résumé"), "resume");
        assert_eq!(
            fold("Straße Æble Øre Łódź Đak"),
            "strasse aeble ore lodz dak"
        );
        assert_eq!(fold("plain text 42"), "plain text 42");
    }
}
