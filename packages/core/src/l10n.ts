/**
 * Translates WatchClub with i18next. The `core` namespace holds the messages the web and mobile
 * apps share, and each app adds its own namespace: `t($ => $.core.signIn.title)`. `i18next-cli`
 * checks the translations against the code, with the settings in `i18next.config.ts`.
 */
import type {Locale} from '@watchclub/api';
import {createInstance, type i18n, type ResourceLanguage, type TFunction} from 'i18next';
import {useTranslation} from 'react-i18next';
import enUs from './l10n/en-us';
import frFr from './l10n/fr-fr';
import plPl from './l10n/pl-pl';

declare module 'i18next' {
  interface CustomTypeOptions {
    // Every message starts with its namespace, as `$.core.signIn.title`
    enableSelector: 'strict';
  }

  interface ResourceNamespaceMap {
    core: typeof enUs;
  }
}

/** The messages of a namespace in each Locale. */
export type Messages = Record<Locale, Record<string, unknown>>;

const SHARED_MESSAGES: Messages = {'en-US': enUs, 'fr-FR': frFr, 'pl-PL': plPl};

/** The Locale every translation is checked against, and the one users get by default. */
const SOURCE_LOCALE: Locale = 'en-US';

/** The Locales WatchClub is translated into. */
// biome-ignore lint/nursery/noUnsafeTypeAssertion: the keys of a Record<Locale, …> are Locales
export const LOCALES = Object.keys(SHARED_MESSAGES) as Locale[];

/**
 * Returns the Locale closest to the languages the user prefers, such as `navigator.languages`:
 * the first one that has a Locale for its language, if not for its region.
 */
export function negotiateLocale(languages: readonly string[]): Locale {
  const language = (tag: string) => tag.split(/[-_]/)[0]?.toLowerCase();
  for (const tag of languages) {
    const locale =
      LOCALES.find(candidate => candidate.toLowerCase() === tag.toLowerCase()) ??
      LOCALES.find(candidate => language(candidate) === language(tag));
    if (locale) {
      return locale;
    }
  }
  return SOURCE_LOCALE;
}

/** Returns i18next translating the shared messages into the Locale. */
export function createI18n(locale: Locale): i18n;
/**
 * Returns i18next translating an app into the Locale, from the shared messages and the app's own
 * namespace.
 */
export function createI18n(locale: Locale, namespace: string, messages: Messages): i18n;
export function createI18n(locale: Locale, namespace?: string, messages?: Messages): i18n {
  const messagesByNamespace = new Map<string, Messages>([['core', SHARED_MESSAGES]]);
  if (namespace !== undefined && messages !== undefined) {
    messagesByNamespace.set(namespace, messages);
  }

  const instance = createInstance();
  instance.init({
    lng: locale,
    fallbackLng: SOURCE_LOCALE,
    resources: Object.fromEntries(
      LOCALES.map(each => {
        const resources: ResourceLanguage = {};
        for (const [name, translations] of messagesByNamespace) {
          resources[name] = translations[each];
        }
        return [each, resources];
      }),
    ),
    ns: [...messagesByNamespace.keys()],
    enableSelector: 'strict',
    // React escapes the text it shows
    interpolation: {escapeValue: false},
    // The messages are bundled, so it translates as soon as it's created
    initAsync: false,
  });
  return instance;
}

/** The units of a relative time, from the largest, with their length in seconds. */
const RELATIVE_TIME_UNITS: ReadonlyArray<[Intl.RelativeTimeFormatUnit, number]> = [
  ['year', 365 * 24 * 60 * 60],
  ['month', 30 * 24 * 60 * 60],
  ['day', 24 * 60 * 60],
  ['hour', 60 * 60],
  ['minute', 60],
  ['second', 1],
];

/**
 * Returns how long ago a time was, or how soon it comes, in the language, in the largest unit it
 * spans: "3 months ago", "in 7 days".
 */
export function formatRelativeTime(time: string, language: string, now = Date.now()): string {
  const seconds = (Date.parse(time) - now) / 1000;
  const [unit, length] = RELATIVE_TIME_UNITS.find(([, each]) => Math.abs(seconds) >= each) ?? [
    'second',
    1,
  ];
  const format = new Intl.RelativeTimeFormat(language, {numeric: 'auto'});
  return format.format(Math.round(seconds / length), unit);
}

/**
 * Returns how long ago a past moment was, as `formatRelativeTime` does. One ahead of the device's
 * clock, which can be behind the server's, was now.
 */
export function formatTimeAgo(time: string, language: string, now = Date.now()): string {
  return formatRelativeTime(time, language, Math.max(now, Date.parse(time)));
}

/** Returns a function that writes a list in the app's language, as `formatList` does. */
export function useFormatList(): (items: readonly string[]) => string {
  const {t} = useTranslation('core');
  return items => formatList(items, t);
}

/**
 * Returns the items as a list, in the language that `t` translates into: "lea and vinz", or
 * "bastou, lea, and vinz".
 */
export function formatList(items: readonly string[], t: TFunction<'core'>): string {
  const last = items.at(-1) ?? '';
  if (items.length < 2) {
    return last;
  }
  const first = items.slice(0, -1).join(', ');
  return items.length === 2
    ? t($ => $.core.lists.two, {first, last})
    : t($ => $.core.lists.threeOrMore, {first, last});
}

/** A language, as the apps show it: its name and a flag. */
export interface LanguageLabel {
  /** Its name in the app's language, on its own, such as "French (Canada)" or "Français (Canada)" */
  name: string;
  /**
   * Its name within a sentence or a list, where French and Polish write it in lower case:
   * "français (Canada)"
   */
  nameInText: string;
  /** The emoji flag of its country, or of the country that speaks it most, such as 🇫🇷, or a globe */
  flag: string;
}

/**
 * Returns the name in `appLanguage` and the flag of a language, from its BCP 47 tag, such as `fr`
 * or `pt-BR`, or null for a tag the platform doesn't know.
 */
export function languageLabel(tag: string, appLanguage: string): LanguageLabel | null {
  try {
    // The language, then its region, as the server names the Player's tracks
    const names = new Intl.DisplayNames([appLanguage], {
      type: 'language',
      languageDisplay: 'standard',
      fallback: 'none',
    });
    const nameInText = names.of(tag);
    if (nameInText === undefined) {
      return null;
    }
    // Adds the likeliest script and region, as `fr-Latn-FR` for `fr`. A region that's no country,
    // such as 419 for Latin America, has no flag: the language's likeliest country's stands for
    // it, else a globe, as for Esperanto's 001, the world
    const locale = new Intl.Locale(tag);
    const country = [
      locale.maximize().region,
      new Intl.Locale(locale.language).maximize().region,
    ].find(region => region !== undefined && /^[A-Z]{2}$/.test(region));
    return {
      name: capitalized(nameInText, appLanguage),
      nameInText,
      flag: country === undefined ? '🌐' : flagEmoji(country),
    };
  } catch (error) {
    // A tag that isn't a language
    if (error instanceof RangeError) {
      return null;
    }
    throw error;
  }
}

/** Returns the text with a capital, in `language`, which starts a label or a list. */
export function capitalized(text: string, language: string): string {
  return text.charAt(0).toLocaleUpperCase(language) + text.slice(1);
}

/** Returns a country's flag emoji, from its ISO 3166-1 code: the regional indicators of its letters. */
function flagEmoji(country: string): string {
  const regionalIndicatorA = 0x1f1e6;
  return String.fromCodePoint(
    ...[...country.toUpperCase()].map(
      letter => regionalIndicatorA + letter.charCodeAt(0) - 'A'.charCodeAt(0),
    ),
  );
}

/** Returns the name of each Locale in the app's language, for Users to pick theirs. */
export function useLocaleNames(): Record<Locale, string> {
  const {t} = useTranslation('core');
  return {
    'en-US': t($ => $.core.settings.englishUs),
    'fr-FR': t($ => $.core.settings.french),
    'pl-PL': t($ => $.core.settings.polish),
  };
}
