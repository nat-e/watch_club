/** The languages to pick from a list, and the search that finds them. */
import {type LanguageLabel, languageLabel} from './l10n';

/** A language of the list. */
export interface PickableLanguage extends LanguageLabel {
  /** Its BCP 47 tag, such as `fr-CA` */
  tag: string;
  /** The words a search finds it by, in lowercase and without accents */
  searchWords: string[];
}

/** ISO 639's two-letter codes, and the three-letter ones that releases use. */
const LANGUAGE_CODES =
  'aa ab af ak am an ar as av ay az ba be bg bi bm bn bo br bs ca ce ch co cr cs cv cy da de dv dz ee el en eo es et eu fa ff fi fil fj fo fr fy ga gd gl gn gu gv ha haw he hi hr ht hu hy ia id ig ik is it iu ja jv ka kg ki kk kl km kn ko kr ks ku kv kw ky la lb lg li ln lo lt lu lv mg mh mi mk ml mn mr ms mt my nb nd ne ng nl nn no nr nv ny oc oj om or os pa pl ps pt qu rm rn ro ru rw sa sc sd se sg si sk sl sm sn so sq sr ss st su sv sw ta te tg th ti tk tn to tr ts tt ty ug uk ur uz ve vi vo wa wo xh yi yo yue za zh zu'.split(
    ' ',
  );

/** The regions and scripts that releases tell apart, as the import does from titles such as VFQ. */
const REGIONAL_TAGS = [
  'en-GB',
  'en-US',
  'es-419',
  'es-ES',
  'fr-CA',
  'fr-FR',
  'pt-BR',
  'pt-PT',
  'zh-Hans',
  'zh-Hant',
];

/**
 * Returns the languages to pick, by name in `appLanguage`. It leaves out those the platform has no
 * name for.
 */
export function languagesToPick(appLanguage: string): PickableLanguage[] {
  return [...LANGUAGE_CODES, ...REGIONAL_TAGS]
    .flatMap<PickableLanguage>(tag => {
      const label = languageLabel(tag, appLanguage);
      if (label === null) {
        return [];
      }
      const ownName = languageLabel(tag, tag)?.name ?? '';
      return [{...label, tag, searchWords: foldedWords(`${label.name} ${ownName} ${tag}`)}];
    })
    .sort((one, other) => one.name.localeCompare(other.name, appLanguage));
}

/**
 * Returns whether the search finds the language: each word typed starts a word of its name, in the
 * app's language or in its own, or of its tag.
 */
export function matchesLanguageSearch(language: PickableLanguage, search: string): boolean {
  return foldedWords(search).every(typed =>
    language.searchWords.some(word => word.startsWith(typed)),
  );
}

/** Returns the words of the text, in lowercase and without accents, to search them. */
function foldedWords(text: string): string[] {
  return (
    text
      .normalize('NFD')
      .replaceAll(/\p{Diacritic}/gu, '')
      .toLowerCase()
      // The marks left are part of words, such as the vowels of "हिन्दी"
      .split(/[^\p{L}\p{M}\p{N}]+/u)
      .filter(word => word !== '')
  );
}
