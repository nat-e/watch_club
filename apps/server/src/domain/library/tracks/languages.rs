//! Language tags, such as `fr-CA`, made canonical with Unicode's CLDR data from however files write
//! them, such as `fre`, `fra` or `pt-br`, so that one language has one code.

use icu_locale::{Locale, LocaleCanonicalizer};
use isolang::Language;

/// The ISO 639 codes that name no language: undetermined, several, none, and others
const NOT_LANGUAGES: &[&str] = &["und", "mul", "zxx", "mis"];

/// Returns the canonical tag of a language however a file writes it, with its script and region
/// when it has them: `fre` → `fr`, `pt-br` → `pt-BR`, `chi-Hant` → `zh-Hant`. None for a language
/// that ISO 639 doesn't know, or one that isn't, such as `und`.
pub(super) fn canonical_tag(text: &str) -> Option<String> {
    let mut locale: Locale = text.trim().parse().ok()?;
    // CLDR's aliases turn ISO 639-2 codes into ISO 639-1 ones, such as `fre` into `fr`. Building
    // the canonicalizer only points at data compiled into the server
    LocaleCanonicalizer::new_common().canonicalize(&mut locale);

    let id = locale.id;
    let language = id.language.as_str();
    if !is_language(language) {
        return None;
    }
    let mut tag = language.to_owned();
    for subtag in [
        id.script.map(|script| script.to_string()),
        id.region.map(|region| region.to_string()),
    ]
    .into_iter()
    .flatten()
    {
        tag.push('-');
        tag.push_str(&subtag);
    }
    Some(tag)
}

/// Returns the language of a canonical tag, without its script and region: `fr-CA` → `fr`.
pub(super) fn language_of(tag: &str) -> &str {
    tag.split_once('-').map_or(tag, |(language, _)| language)
}

/// Returns whether ISO 639 knows the code as a language.
fn is_language(code: &str) -> bool {
    let known = match code.len() {
        2 => Language::from_639_1(code).is_some(),
        3 => Language::from_639_3(code).is_some(),
        _ => false,
    };
    known && !NOT_LANGUAGES.contains(&code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_the_tags_files_write_canonical() {
        let tags = [
            ("fre", Some("fr")),
            ("fra", Some("fr")),
            ("fr", Some("fr")),
            ("ger", Some("de")),
            ("eng", Some("en")),
            ("pt-br", Some("pt-BR")),
            ("fr-CA", Some("fr-CA")),
            ("es-419", Some("es-419")),
            ("chi-Hant", Some("zh-Hant")),
            ("yue", Some("yue")),
            ("und", None),
            ("xx", None),
            ("english", None),
            ("", None),
        ];

        for (written, canonical) in tags {
            assert_eq!(canonical_tag(written).as_deref(), canonical, "{written}");
        }
    }

    #[test]
    fn returns_the_language_of_a_tag() {
        assert_eq!(language_of("fr-CA"), "fr");
        assert_eq!(language_of("zh-Hant"), "zh");
        assert_eq!(language_of("en"), "en");
    }
}
