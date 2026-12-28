//! Language tags, such as `fr-CA`, made canonical with Unicode's CLDR data from however files write
//! them, such as `fre`, `fra` or `pt-br`, so that one language has one code.

use icu_locale::{
    LanguageIdentifier, Locale, LocaleCanonicalizer, langid,
    names::{DisplayNamesPreferences, RegionDisplayName, ScriptDisplayName},
};
use isolang::Language;

/// The two written forms of Norwegian, which have codes of their own: Bokmål and Nynorsk
const NORWEGIAN_WRITTEN_FORMS: &[&str] = &["nb", "nn"];

/// The ISO 639 codes that name no language: undetermined, several, none, and others
const NOT_LANGUAGES: &[&str] = &["und", "mul", "zxx", "mis"];

/// The code of Japanese that titles often have, though it isn't ISO 639's
const JAPANESE_CODE_IN_TITLES: &str = "jap";

/// Returns the canonical tag of a language however a file writes it, with its script and region
/// when it has them: `fre` → `fr`, `pt-br` → `pt-BR`, `chi-Hant` → `zh-Hant`. None for a language
/// that ISO 639 doesn't know, or one that isn't, such as `und`.
///
/// It leaves out the rest of a tag, such as the variant of `ca-valencia`, which files have too.
pub(in crate::domain::library) fn canonical_tag(text: &str) -> Option<String> {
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

/// Returns the canonical tag of a code that a title has, such as `pt-br`, or None when it's more
/// than a language with a script and a region that have names: the words of titles can look like a
/// tag, as in "No-Music" and "No-Subs".
pub(crate) fn tag_in_title(text: &str) -> Option<String> {
    if text.eq_ignore_ascii_case(JAPANESE_CODE_IN_TITLES) {
        return Some("ja".to_owned());
    }

    let id: LanguageIdentifier = text.parse().ok()?;
    let english = DisplayNamesPreferences::from(&langid!("en"));
    let has_only_known_parts = id.variants.is_empty()
        && id
            .script
            .is_none_or(|script| ScriptDisplayName::try_new_heavy(english, script).is_ok())
        && id
            .region
            .is_none_or(|region| RegionDisplayName::try_new_light(english, region).is_ok());

    has_only_known_parts.then(|| canonical_tag(text)).flatten()
}

/// Returns the language of a canonical tag, without its script and region: `fr-CA` → `fr`.
pub(crate) fn language_of(tag: &str) -> &str {
    tag.split_once('-').map_or(tag, |(language, _)| language)
}

/// Returns the region of a canonical tag, such as `CA` for `fr-CA`, or None when it names none, as
/// `fr` and `zh-Hans` do.
pub(crate) fn region_of(tag: &str) -> Option<&str> {
    // A script has four letters, a region two letters or three digits
    tag.split('-').skip(1).find(|subtag| subtag.len() != 4)
}

/// Returns the language that a canonical tag counts as, without its script and region: Bokmål and
/// Nynorsk are Norwegian, so `nb-NO` → `no`.
pub(crate) fn spoken_language_of(tag: &str) -> &str {
    let language = language_of(tag);
    if NORWEGIAN_WRITTEN_FORMS.contains(&language) {
        "no"
    } else {
        language
    }
}

/// Returns whether two canonical tags are the same language, whatever their regions, such as `fr-CA`
/// and `fr`. Bokmål and Nynorsk are Norwegian.
pub(crate) fn same_language(tag: &str, other: &str) -> bool {
    spoken_language_of(tag) == spoken_language_of(other)
}

/// Returns the items whose tag is in the same language as the wanted one, whatever their regions, in
/// their order. When some have its exact code, such as Nynorsk's, it leaves out those that don't,
/// such as Bokmål.
pub(crate) fn filter_by_language<'a, T>(
    items_with_tags: impl IntoIterator<Item = (T, Option<&'a str>)>,
    wanted_tag: &str,
) -> Vec<T> {
    let wanted_code = language_of(wanted_tag);
    let (with_exact_code, others): (Vec<_>, Vec<_>) = items_with_tags
        .into_iter()
        .filter_map(|(item, tag)| Some((item, tag?)))
        .filter(|(_, tag)| same_language(tag, wanted_tag))
        .partition(|(_, tag)| language_of(tag) == wanted_code);

    let kept = if with_exact_code.is_empty() {
        others
    } else {
        with_exact_code
    };
    kept.into_iter().map(|(item, _)| item).collect()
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
            ("ca-valencia", Some("ca")),
            ("en-US-x-dub", Some("en-US")),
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
    fn takes_no_words_for_the_tag_of_a_title() {
        assert_eq!(tag_in_title("FRE").as_deref(), Some("fr"));
        assert_eq!(tag_in_title("pt-br").as_deref(), Some("pt-BR"));
        assert_eq!(tag_in_title("es-419").as_deref(), Some("es-419"));
        assert_eq!(tag_in_title("zh-Hant").as_deref(), Some("zh-Hant"));
        assert_eq!(tag_in_title("JAP").as_deref(), Some("ja"));
        for words in [
            "No-Music",
            "In-Stereo",
            "en-US-Atmos",
            "en-x-dub",
            "English",
            "No-Subs",
            "en-Mono",
            "en-640",
            "en-192",
            "co-op",
        ] {
            assert_eq!(tag_in_title(words), None, "{words}");
        }
    }

    #[test]
    fn returns_the_language_of_a_tag() {
        assert_eq!(language_of("fr-CA"), "fr");
        assert_eq!(language_of("zh-Hant"), "zh");
        assert_eq!(language_of("en"), "en");
    }

    #[test]
    fn returns_the_region_of_a_tag() {
        assert_eq!(region_of("fr-CA"), Some("CA"));
        assert_eq!(region_of("zh-Hant-HK"), Some("HK"));
        assert_eq!(region_of("es-419"), Some("419"));
        assert_eq!(region_of("zh-Hant"), None);
        assert_eq!(region_of("fr"), None);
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
            filter_by_language(tags.iter().map(|tag| (*tag, Some(*tag))), wanted)
        };

        assert_eq!(in_language(&["nb", "en", "nn-NO"], "nn"), ["nn-NO"]);
        assert_eq!(in_language(&["nb", "en", "nn-NO"], "no"), ["nb", "nn-NO"]);
        assert_eq!(in_language(&["fr-CA", "fr"], "fr-FR"), ["fr-CA", "fr"]);
        assert_eq!(in_language(&["en"], "no"), [] as [&str; 0]);
        assert_eq!(
            filter_by_language([("no tag", None)], "no"),
            [] as [&str; 0]
        );
    }
}
