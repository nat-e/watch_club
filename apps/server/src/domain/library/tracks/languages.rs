//! Language tags, such as `fr-CA`, made canonical with Unicode's CLDR data from however files write
//! them, such as `fre`, `fra` or `pt-br`, so that one language has one code.

use icu_locale::{Locale, LocaleCanonicalizer};
use isolang::Language;

/// Norwegian, and its two written forms, which have codes of their own: Bokmål and Nynorsk
const NORWEGIAN: &[&str] = &["no", "nb", "nn"];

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

/// Returns whether two canonical tags are the same language, whatever their regions, such as `fr-CA`
/// and `fr`. Bokmål and Nynorsk are Norwegian.
pub(in crate::domain) fn same_language(tag: &str, other: &str) -> bool {
    let (language, other_language) = (language_of(tag), language_of(other));
    language == other_language
        || (NORWEGIAN.contains(&language) && NORWEGIAN.contains(&other_language))
}

/// Returns the items in the same language as the wanted tag, whatever their regions, in their order.
/// When some have its exact code, such as Nynorsk's, it leaves out those that don't, such as Bokmål.
pub(in crate::domain) fn filter_by_language<'a, T>(
    items: Vec<T>,
    wanted_tag: &str,
    tag_of: impl Fn(&T) -> Option<&'a str>,
) -> Vec<T> {
    let has_exact_code =
        |item: &T| tag_of(item).is_some_and(|tag| language_of(tag) == language_of(wanted_tag));
    let some_have_exact_code = items.iter().any(has_exact_code);

    items
        .into_iter()
        .filter(|item| {
            if some_have_exact_code {
                has_exact_code(item)
            } else {
                tag_of(item).is_some_and(|tag| same_language(tag, wanted_tag))
            }
        })
        .collect()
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

    #[test]
    fn compares_languages_whatever_their_regions() {
        assert!(same_language("fr-CA", "fr"));
        assert!(same_language("zh-Hant", "zh-Hans"));
        assert!(!same_language("fr", "en"));
    }

    #[test]
    fn counts_both_written_forms_of_norwegian_as_norwegian() {
        for (tag, other) in [("no", "nb"), ("nn-NO", "no"), ("nb", "nn")] {
            assert!(same_language(tag, other), "{tag} {other}");
        }
        assert!(!same_language("nb", "da"));
        assert!(!same_language("sv", "no"));
    }

    #[test]
    fn filters_by_the_exact_code_when_some_have_it() {
        let in_language = |tags: &[&'static str], wanted| {
            filter_by_language(tags.to_vec(), wanted, |tag| Some(*tag))
        };

        assert_eq!(in_language(&["nb", "en", "nn-NO"], "nn"), ["nn-NO"]);
        assert_eq!(in_language(&["nb", "en", "nn-NO"], "no"), ["nb", "nn-NO"]);
        assert_eq!(in_language(&["fr-CA", "fr"], "fr-FR"), ["fr-CA", "fr"]);
        assert_eq!(in_language(&["en"], "no"), [] as [&str; 0]);
    }
}
