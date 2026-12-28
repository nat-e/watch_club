//! Comparing texts that people write in many ways, such as titles and names.

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Returns the text in lowercase, without accents, and with straight apostrophes: "Québécois" →
/// "quebecois", "d’Espagne" → "d'espagne".
pub(crate) fn fold_case_and_accents(text: &str) -> String {
    text.to_lowercase()
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .map(|c| if c == '’' { '\'' } else { c })
        .collect()
}

/// Returns the words of the text, in lowercase and without accents: "Norwegian Bokmål" →
/// `norwegian`, `bokmal`.
pub(crate) fn folded_words(text: &str) -> Vec<String> {
    fold_case_and_accents(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_the_words_of_any_script() {
        let texts: [(&str, &[&str]); 5] = [
            ("Norwegian Bokmål", &["norwegian", "bokmal"]),
            // An accent apart from its letter
            ("Franc\u{327}ais (5.1)", &["francais", "5", "1"]),
            // Marks that are no letters would cut the word
            ("हिन्दी", &["हनद"]),
            ("中文（繁體）", &["中文", "繁體"]),
            (" - ", &[]),
        ];

        for (text, words) in texts {
            assert_eq!(folded_words(text), words, "{text}");
        }
    }
}
