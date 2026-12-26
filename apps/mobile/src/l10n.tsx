/**
 * Translates the app into the signed-in User's Locale, or else the device's. Its own messages are
 * in the `mobile` namespace, beside the `core` one it shares with the web app.
 */
// Hermes has no Intl.PluralRules, which i18next needs to choose plural forms. Each Locale needs its
// language's data
import '@formatjs/intl-pluralrules/polyfill.js';
import '@formatjs/intl-pluralrules/locale-data/en.js';
import '@formatjs/intl-pluralrules/locale-data/fr.js';
import '@formatjs/intl-pluralrules/locale-data/pl.js';
// Nor Intl.Locale and Intl.DisplayNames, which a Content's original language needs, for its flag
// and its name. Intl.Locale needs Intl.getCanonicalLocales
import '@formatjs/intl-getcanonicallocales/polyfill.js';
import '@formatjs/intl-locale/polyfill.js';
import '@formatjs/intl-displaynames/polyfill.js';
import '@formatjs/intl-displaynames/locale-data/en.js';
import '@formatjs/intl-displaynames/locale-data/fr.js';
import '@formatjs/intl-displaynames/locale-data/pl.js';
// Nor Intl.RelativeTimeFormat, which writes how long ago something was, such as "2 days ago"
import '@formatjs/intl-relativetimeformat/polyfill.js';
import '@formatjs/intl-relativetimeformat/locale-data/en.js';
import '@formatjs/intl-relativetimeformat/locale-data/fr.js';
import '@formatjs/intl-relativetimeformat/locale-data/pl.js';
import {createI18n, type Messages, negotiateLocale} from '@watchclub/core/l10n';
import {getLocales} from 'expo-localization';
import {type ReactNode, useMemo} from 'react';
import {I18nextProvider} from 'react-i18next';
import enUs from '@/l10n/en-us';
import frFr from '@/l10n/fr-fr';
import plPl from '@/l10n/pl-pl';
import {useSession} from '@/session';

declare module 'i18next' {
  interface ResourceNamespaceMap {
    mobile: typeof enUs;
  }
}

const MESSAGES: Messages = {'en-US': enUs, 'fr-FR': frFr, 'pl-PL': plPl};

/** The translations into the User's Locale, for the screens inside it. */
export function Localization({children}: {children: ReactNode}) {
  const {user} = useSession();
  const locale =
    user?.preferences.locale ?? negotiateLocale(getLocales().map(locale => locale.languageTag));
  const i18n = useMemo(() => createI18n(locale, 'mobile', MESSAGES), [locale]);
  return <I18nextProvider i18n={i18n}>{children}</I18nextProvider>;
}
